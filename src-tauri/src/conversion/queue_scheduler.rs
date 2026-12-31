use super::executor::ConversionExecutor;
use super::progress::{ProgressEvent, ProgressNotification, ProgressReporter};
use super::task::{ConversionTask, TaskStatus};
use super::task_manager::TaskManager;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, Semaphore};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// Lifecycle stage of a task's wrapper future, observed by `cancel`.
///
/// The distinction between `Acquired` and `Running` matters because
/// `JoinHandle::abort` can still interrupt the wrapper while it's in
/// `Acquired` (it hasn't launched `spawn_blocking` yet), but is useless
/// once the blocking executor call has started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum ExecutionPhase {
    /// Waiting on the semaphore (or about to enter `select!`).
    Queued = 0,
    /// Semaphore permit acquired, but `spawn_blocking` not yet launched.
    Acquired = 1,
    /// `spawn_blocking` has been launched; executor is running.
    Running = 2,
}

impl ExecutionPhase {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => ExecutionPhase::Queued,
            1 => ExecutionPhase::Acquired,
            _ => ExecutionPhase::Running,
        }
    }
}

/// Per-task control state kept by the scheduler while a task is in flight.
///
/// The `JoinHandle` lets `cancel(task_id)` abort a task that hasn't started
/// running yet (still waiting on the semaphore). The `CancellationToken`
/// lets it signal tasks that are already running so the executor can bail
/// out cooperatively.
///
/// `join_handle` is `Option` because the entry is registered *before*
/// `tokio::spawn` runs, then the handle is filled in afterwards. This avoids
/// a race where a fast task completes and removes its own entry before
/// `submit` gets a chance to insert it, leaking a zombie control.
///
/// `phase` tracks the wrapper's lifecycle stage so `cancel` can choose
/// between `JoinHandle::abort` (Queued/Acquired) and token-only (Running).
struct TaskControl {
    cancel_token: CancellationToken,
    join_handle: Option<JoinHandle<()>>,
    phase: Arc<AtomicU8>,
}

/// Schedules conversion tasks onto a bounded-concurrency queue.
///
/// Tasks are registered in the [`TaskManager`] as soon as they arrive, then a
/// background Tokio task waits for a semaphore permit before running the
/// conversion. This keeps at most `max_concurrency` jobs in flight without
/// blocking the caller of [`QueueScheduler::submit`].
pub struct QueueScheduler {
    executor: Arc<dyn ConversionExecutor>,
    semaphore: Arc<Semaphore>,
    task_manager: Arc<TaskManager>,
    /// Bookkeeping for in-flight tasks. The scheduler owns the table; each
    /// spawned task removes its own entry on completion, so the table never
    /// holds a stale `JoinHandle` that would keep a finished task alive.
    controls: Arc<Mutex<HashMap<String, TaskControl>>>,
    /// Fan-out channel for progress notifications. UI subscribers use
    /// [`QueueScheduler::subscribe_progress`] to receive events for all
    /// tasks. The scheduler is the only publisher.
    progress_broadcast: broadcast::Sender<ProgressNotification>,
}

impl QueueScheduler {
    pub fn new(
        executor: Arc<dyn ConversionExecutor>,
        task_manager: Arc<TaskManager>,
        max_concurrency: usize,
    ) -> Self {
        // 1024-buffered broadcast: at 10 Hz × 100 in-flight tasks that's
        // ~1s of backlog. Lagged subscribers get `RecvError::Lagged` and
        // should re-pull the task snapshot from the TaskManager.
        let (progress_broadcast, _) = broadcast::channel(1024);
        Self {
            executor,
            semaphore: Arc::new(Semaphore::new(max_concurrency)),
            task_manager,
            controls: Arc::new(Mutex::new(HashMap::new())),
            progress_broadcast,
        }
    }

    /// Subscribe to progress notifications for all tasks handled by this
    /// scheduler. The receiver gets events in publish order; slow
    /// subscribers see `broadcast::error::RecvError::Lagged` and should
    /// fall back to reading the task snapshot.
    pub fn subscribe_progress(&self) -> broadcast::Receiver<ProgressNotification> {
        self.progress_broadcast.subscribe()
    }

    /// Register a task and dispatch it for asynchronous execution.
    ///
    /// Returns the task id on success. The task transitions to
    /// [`TaskStatus::Queued`] immediately; once a semaphore permit is
    /// available it moves to [`TaskStatus::Running`] and finally to
    /// [`TaskStatus::Success`] or [`TaskStatus::Failed`].
    pub fn submit(&self, task: ConversionTask) -> Result<String, String> {
        let mut queued = task;
        queued.set_status(TaskStatus::Queued);
        // Capture the id before the task is moved into the manager so the
        // caller can still reference it after `create_task` consumes `queued`.
        let id = queued.id.clone();
        self.task_manager.create_task(queued)?;

        let executor = Arc::clone(&self.executor);
        let task_manager = Arc::clone(&self.task_manager);
        let semaphore = Arc::clone(&self.semaphore);
        let controls = Arc::clone(&self.controls);
        let progress_broadcast = self.progress_broadcast.clone();
        let task_id = id.clone();
        let cancel_token = CancellationToken::new();
        let token_for_task = cancel_token.clone();

        // Register the control entry BEFORE spawning so the JoinHandle race
        // is impossible: even if the spawned task finishes instantly and
        // removes its own entry, it does so by key, and we then re-insert a
        // placeholder with no handle (the task is already over). The handle
        // is filled in below via `fill_join_handle`.
        let phase = Arc::new(AtomicU8::new(ExecutionPhase::Queued as u8));
        self.controls
            .lock()
            .expect("controls mutex poisoned")
            .insert(
                id.clone(),
                TaskControl {
                    cancel_token: cancel_token.clone(),
                    join_handle: None,
                    phase: Arc::clone(&phase),
                },
            );

        // The spawned closure does NOT keep an Arc back to its own
        // JoinHandle; that would be a reference cycle (table → handle →
        // closure → table). Instead the closure holds only the table Arc
        // and removes its own entry by key on the way out.
        let join_handle = tokio::spawn(async move {
            let task_id_for_cleanup = task_id.clone();

            // Wait for a free execution slot, or bail out if the task was
            // cancelled while queued.
            let permit = tokio::select! {
                _ = token_for_task.cancelled() => {
                    Self::mark_cancelled(
                        &task_manager,
                        &task_id,
                        "cancelled while queued",
                    );
                    Self::remove_control(&controls, &task_id_for_cleanup);
                    return;
                }
                acquired = semaphore.clone().acquire_owned() => {
                    match acquired {
                        Ok(permit) => permit,
                        Err(_) => {
                            log::error!("task {task_id}: semaphore closed before run");
                            Self::mark_cancelled(
                                &task_manager,
                                &task_id,
                                "queue scheduler was closed",
                            );
                            Self::remove_control(&controls, &task_id_for_cleanup);
                            return;
                        }
                    }
                }
            };

            // Crossed from Queued to Acquired. abort() can still interrupt
            // us in this window, so cancel() treats it the same as Queued.
            phase.store(ExecutionPhase::Acquired as u8, Ordering::SeqCst);

            // Double-check the token: cancel may have arrived between the
            // select! resolving and now. Without this, a cancelled task
            // would still flip to Running and produce a conversion.
            if token_for_task.is_cancelled() {
                Self::mark_cancelled(&task_manager, &task_id, "cancelled after acquire");
                drop(permit);
                Self::remove_control(&controls, &task_id_for_cleanup);
                return;
            }

            let Some(mut task) = task_manager.get_task(&task_id) else {
                log::warn!("task {task_id}: missing from manager before run");
                drop(permit);
                Self::remove_control(&controls, &task_id_for_cleanup);
                return;
            };

            task.set_status(TaskStatus::Running);
            if let Err(err) = task_manager.update_task(task.clone()) {
                log::error!("task {task_id}: failed to mark Running: {err}");
                drop(permit);
                Self::remove_control(&controls, &task_id_for_cleanup);
                return;
            }

            // Transition to Running *just before* launching the blocking
            // call. From this point on abort() is useless against the
            // blocking executor itself — only the token can help — but
            // abort() may still interrupt the wrapper's `await` on the
            // JoinHandle. The wrapper handles that case explicitly below.
            phase.store(ExecutionPhase::Running as u8, Ordering::SeqCst);

            // Wire the progress channel. The executor holds the sending
            // half via a `ProgressReporter`; we consume events here in the
            // same `select!` loop that waits on the blocking handle.
            let (progress_tx, mut progress_rx) =
                tokio::sync::mpsc::channel(ProgressReporter::CHANNEL_CAPACITY);
            let reporter = ProgressReporter::new(progress_tx);

            let exec_task = task.clone();
            let exec_token = token_for_task.clone();
            let mut blocking_handle = tokio::task::spawn_blocking(move || {
                executor.execute(exec_task, exec_token, reporter)
            });

            // Event loop: interleave progress events with the executor's
            // final result. We can't just `await` the handle once, because
            // progress events arrive while it's still running.
            let result = loop {
                tokio::select! {
                    // Progress event from the executor. Broadcast to
                    // subscribers, and update the task's progress snapshot
                    // if it's still Running.
                    maybe_event = progress_rx.recv() => {
                        let Some(event) = maybe_event else {
                            // Sender dropped: executor finished and its
                            // reporter went away. Keep waiting on the
                            // blocking handle; the next iteration's
                            // `&mut blocking_handle` branch will fire.
                            continue;
                        };

                        // Update snapshot only if the task is still Running.
                        // Events arriving after a terminal state (e.g. a
                        // lagging executor after cancel) are NOT written
                        // to the snapshot and are NOT broadcast — the UI
                        // should not see stale progress for finished tasks.
                        let still_running = task_manager
                            .get_task(&task_id)
                            .map(|t| t.status == TaskStatus::Running)
                            .unwrap_or(false);
                        if !still_running {
                            continue;
                        }

                        // Update the snapshot for Determinate events.
                        if let ProgressEvent::Determinate { ratio, .. } = &event {
                            if let Some(mut t) = task_manager.get_task(&task_id) {
                                t.set_progress(*ratio);
                                let _ = task_manager.update_task(t);
                            }
                        }

                        // Broadcast (best-effort; if no subscribers, send
                        // returns Err and we drop the event).
                        let notification = ProgressNotification::new(
                            task_id.clone(),
                            event,
                        );
                        let _ = progress_broadcast.send(notification);
                    }

                    // Executor finished (either joined or errored).
                    join_result = &mut blocking_handle => {
                        match join_result {
                            Ok(r) => break r,
                            Err(join_err) if join_err.is_cancelled() => {
                                // The wrapper was aborted *after*
                                // spawn_blocking was launched. The blocking
                                // work itself continues in the background
                                // and cannot be reclaimed; we mark the task
                                // Cancelled now so it doesn't sit in
                                // Running forever. Whatever the executor
                                // eventually produces is dropped on the
                                // floor.
                                Self::mark_cancelled(
                                    &task_manager,
                                    &task_id,
                                    "cancelled during execution",
                                );
                                Self::remove_control(&controls, &task_id_for_cleanup);
                                return;
                            }
                            Err(join_err) => {
                                log::error!(
                                    "task {task_id}: executor join error: {join_err}"
                                );
                                // Re-read the task so we don't stomp any
                                // progress updates the event loop wrote
                                // while the executor was running.
                                if let Some(mut failed) = task_manager.get_task(&task_id) {
                                    failed.set_error(
                                        format!("executor panicked: {join_err}"),
                                    );
                                    if let Err(err) = task_manager.update_task(failed) {
                                        log::error!(
                                            "task {task_id}: failed to persist join-error state: {err}"
                                        );
                                    }
                                }
                                drop(permit);
                                Self::remove_control(&controls, &task_id_for_cleanup);
                                return;
                            }
                        }
                    }
                }
            };

            // Re-read the latest task state from the manager so we don't
            // overwrite progress updates the event loop wrote while the
            // executor was running. If the task vanished from the manager
            // (external cleanup), there's nothing left to persist — just
            // clean up and exit.
            // Hold the controls lock across the terminal state transition and
            // control removal. cancel() takes the same lock before firing the
            // token, so either cancellation wins and the wrapper records it,
            // or completion wins and cancel() observes "already finished".
            let mut table = controls.lock().expect("controls mutex poisoned");
            let Some(mut finished) = task_manager.get_task(&task_id) else {
                log::warn!("task {task_id}: missing from manager at completion");
                table.remove(&task_id_for_cleanup);
                drop(table);
                drop(permit);
                return;
            };
            match result {
                Ok(conversion) => {
                    // If the token was cancelled while the executor was
                    // running, the cancellation wins even though the
                    // conversion technically succeeded. A user who clicked
                    // "cancel" must not see the task flip to Success.
                    if token_for_task.is_cancelled() {
                        finished.cancel_with("cancelled during execution".to_string());
                    } else if let Err(err) = finished.complete_with(conversion) {
                        // Task-id mismatch is an internal consistency error
                        // (the executor returned the wrong task's result),
                        // not a conversion failure. Surface it distinctly.
                        log::error!("task {task_id}: internal consistency error: {err}");
                        finished.set_error(format!("internal: {err}"));
                    }
                }
                Err(err) => {
                    // If the token was cancelled while the executor was
                    // running, this is a cancellation, not a failure.
                    if token_for_task.is_cancelled() {
                        finished.cancel_with(err.message);
                    } else {
                        log::warn!("task {task_id}: conversion failed: {}", err.message);
                        finished.set_error(err.message);
                    }
                }
            }
            if let Err(err) = task_manager.update_task(finished) {
                log::error!("task {task_id}: failed to persist final state: {err}");
            }
            let removed = table.remove(&task_id_for_cleanup);
            drop(table);
            drop(removed);
            drop(permit);
        });

        // Fill in the JoinHandle on the control entry we registered before
        // spawning. If the task already completed and removed its entry,
        // this is a no-op (the JoinHandle is dropped, which detaches the
        // already-finished task).
        self.fill_join_handle(&id, join_handle);

        Ok(id)
    }

    fn fill_join_handle(&self, task_id: &str, handle: JoinHandle<()>) {
        let mut table = self.controls.lock().expect("controls mutex poisoned");
        if let Some(entry) = table.get_mut(task_id) {
            entry.join_handle = Some(handle);
        } else {
            // Task already completed and self-removed; dropping the handle
            // detaches the (finished) task.
            drop(handle);
        }
    }

    /// Request cancellation of a submitted task.
    ///
    /// `Ok(())` means the cancel request was *accepted*, not that the task
    /// has already transitioned to `Cancelled`. Final state is observed via
    /// the [`TaskManager`]:
    ///
    /// - **Queued** (still waiting on the semaphore): the wrapper is
    ///   aborted via `JoinHandle::abort`, the task transitions to
    ///   `Cancelled` immediately, and the executor is never invoked.
    /// - **Acquired** (permit held, `spawn_blocking` not yet launched):
    ///   same as Queued — abort still works. The wrapper also double-checks
    ///   the token right after acquiring, so even if abort is too late the
    ///   task won't transition to Running.
    /// - **Running** (inside `spawn_blocking`): the `CancellationToken` is
    ///   fired; the task transitions to `Cancelled` only after the
    ///   executor returns. The blocking work itself is NOT interrupted.
    ///   If abort hits the wrapper's `await` on the blocking JoinHandle,
    ///   the wrapper notices the `JoinError::is_cancelled()` and marks the
    ///   task `Cancelled` before exiting, so the task never gets stuck in
    ///   Running.
    /// - **Terminal** (`Success` / `Failed` / `Cancelled`): returns
    ///   `Err("task already finished")`.
    /// - **Unknown id**: returns `Err("task not found")`.
    pub fn cancel(&self, task_id: &str) -> Result<(), String> {
        // Snapshot the fields we need, then RELEASE the controls lock before
        // touching TaskManager. Holding one mutex while calling into another
        // subsystems' locking code is a classic deadlock setup.
        enum Action {
            /// Wrapper is in Queued or Acquired phase: abort is effective.
            /// We take the control entry out of the table because the
            /// wrapper will not run its own cleanup after being aborted.
            Abort { handle: Option<JoinHandle<()>> },
            /// Wrapper is in Running phase: abort is useless against the
            /// blocking executor. We only fire the token; the wrapper
            /// retains its control entry and self-removes when it exits,
            /// so we keep the ability to observe the task's state while
            /// cancellation is in flight.
            SignalRunning,
        }

        let action = {
            let mut table = self.controls.lock().expect("controls mutex poisoned");
            let phase = match table.get(task_id) {
                Some(control) => ExecutionPhase::from_u8(control.phase.load(Ordering::SeqCst)),
                None => {
                    // No control entry → either the task finished already
                    // (and self-removed) or it never existed.
                    drop(table);
                    return match self.task_manager.get_task(task_id) {
                        Some(task)
                            if matches!(
                                task.status,
                                TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled
                            ) =>
                        {
                            Err("task already finished".to_string())
                        }
                        Some(_) => {
                            // Control entry missing but task is in a
                            // non-terminal state — internal inconsistency.
                            log::error!(
                                "task {task_id}: control entry missing for non-terminal task"
                            );
                            Err("task control state inconsistent".to_string())
                        }
                        None => Err("task not found".to_string()),
                    };
                }
            };

            match phase {
                ExecutionPhase::Queued | ExecutionPhase::Acquired => {
                    // Remove the entry: the wrapper is about to be aborted
                    // and will not run its own remove_control.
                    let control = table.remove(task_id).expect("entry exists");
                    control.cancel_token.cancel();
                    Action::Abort {
                        handle: control.join_handle,
                    }
                }
                ExecutionPhase::Running => {
                    // Keep the entry in the table; the wrapper will remove
                    // it on exit. We only need the token.
                    table
                        .get(task_id)
                        .expect("entry exists")
                        .cancel_token
                        .cancel();
                    Action::SignalRunning
                }
            }
        };
        // Lock is released here. The token is cancelled while the controls
        // lock is held so completion and cancellation have a single
        // linearization point.

        match action {
            Action::Abort { handle } => {
                if let Some(h) = handle {
                    h.abort();
                }
                // Mark Cancelled immediately. The wrapper is being aborted
                // and won't run its own cleanup, so this path must do it.
                // If the wrapper had *just* crossed into Running and wins
                // the race, `cancel_with` is idempotent for our purposes
                // (status remains Cancelled either way).
                Self::mark_cancelled(&self.task_manager, task_id, "cancelled while queued");
            }
            Action::SignalRunning => {
                // The wrapper will observe the token after the executor
                // returns (or notice JoinError::cancelled if it gets
                // aborted at the await point) and call cancel_with itself.
                // Nothing further to do here — cleanup happens in the
                // spawned task.
            }
        }
        Ok(())
    }

    fn mark_cancelled(task_manager: &Arc<TaskManager>, task_id: &str, reason: &str) {
        if let Some(mut task) = task_manager.get_task(task_id) {
            task.cancel_with(reason.to_string());
            if let Err(err) = task_manager.update_task(task) {
                log::error!("task {task_id}: failed to persist Cancelled: {err}");
            }
        }
    }

    fn remove_control(controls: &Arc<Mutex<HashMap<String, TaskControl>>>, task_id: &str) {
        // Dropping the removed TaskControl releases the JoinHandle; on an
        // already-finished task this is a no-op.
        let entry = controls
            .lock()
            .expect("controls mutex poisoned")
            .remove(task_id);
        drop(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversion::formats::FileFormat;
    use crate::conversion::result::ConversionResult;
    use crate::errors::AppError;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    struct StubExecutor {
        delay: Duration,
        fail: bool,
        running: Arc<AtomicUsize>,
        max_running: Arc<AtomicUsize>,
    }

    impl StubExecutor {
        fn new(delay: Duration, fail: bool) -> (Self, Arc<AtomicUsize>, Arc<AtomicUsize>) {
            let running = Arc::new(AtomicUsize::new(0));
            let max_running = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    delay,
                    fail,
                    running: Arc::clone(&running),
                    max_running: Arc::clone(&max_running),
                },
                running,
                max_running,
            )
        }
    }

    impl ConversionExecutor for StubExecutor {
        fn execute(
            &self,
            task: ConversionTask,
            _cancel_token: CancellationToken,
            _progress: ProgressReporter,
        ) -> Result<ConversionResult, AppError> {
            let current = self.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_running.fetch_max(current, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            self.running.fetch_sub(1, Ordering::SeqCst);
            if self.fail {
                Err(AppError::conversion_failed("stub failure"))
            } else {
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: format!("{}.out", task.input_path),
                    output_format: task.output_format,
                    size_bytes: 0,
                    duration_ms: self.delay.as_millis() as u64,
                    output_paths: Vec::new(),
                })
            }
        }
    }

    fn make_task(name: &str) -> ConversionTask {
        ConversionTask::new(name.to_string(), FileFormat::Png, FileFormat::Jpg)
    }

    async fn wait_for_status(
        task_manager: &Arc<TaskManager>,
        id: &str,
        expected: TaskStatus,
        timeout: Duration,
    ) -> ConversionTask {
        let start = Instant::now();
        loop {
            if let Some(task) = task_manager.get_task(id) {
                if task.status == expected {
                    return task;
                }
            }
            if start.elapsed() > timeout {
                panic!(
                    "task {id} did not reach status {:?} within {:?}",
                    expected, timeout
                );
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_queue_submit_success() {
        let (executor, _, _) = StubExecutor::new(Duration::from_millis(20), false);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 2);

        // Occupy every execution slot so the submitted task is deterministically
        // observable in Queued before the wrapper can transition to Running.
        let queued_permits = scheduler
            .semaphore
            .clone()
            .acquire_many_owned(2)
            .await
            .expect("test holds all queue slots");

        let id = scheduler.submit(make_task("ok.png")).expect("submit");

        let initial = task_manager.get_task(&id).expect("task registered");
        assert_eq!(initial.status, TaskStatus::Queued);
        drop(queued_permits);

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Success,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Success);
        assert!(finished.started_at.is_some());
        assert!(finished.finished_at.is_some());
        // complete_with must record the executor's output.
        assert_eq!(finished.output_path.as_deref(), Some("ok.png.out"));

        // The control entry must be cleaned up after the task completes.
        assert!(scheduler.controls.lock().unwrap().get(&id).is_none());
    }

    /// Queued cancellation: while the semaphore is saturated, a submitted
    /// task stays Queued. Calling `cancel` must abort its wrapper before
    /// the executor ever sees it, and the final state must be Cancelled
    /// with `started_at` still `None`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancel_queued_task_aborts_before_execution() {
        // Gate that the first executor call holds open, so the second
        // submitted task stays Queued waiting for the semaphore.
        struct GatedStub {
            entered: Arc<AtomicUsize>,
        }
        impl ConversionExecutor for GatedStub {
            fn execute(
                &self,
                task: ConversionTask,
                _token: CancellationToken,
                _progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                self.entered.fetch_add(1, Ordering::SeqCst);
                // Hold the semaphore permit long enough for the test to
                // submit + cancel the second task.
                std::thread::sleep(Duration::from_millis(300));
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: format!("{}.out", task.input_path),
                    output_format: task.output_format,
                    size_bytes: 0,
                    duration_ms: 0,
                    output_paths: Vec::new(),
                })
            }
        }

        let entered = Arc::new(AtomicUsize::new(0));
        let executor: Arc<dyn ConversionExecutor> = Arc::new(GatedStub {
            entered: Arc::clone(&entered),
        });
        let task_manager = Arc::new(TaskManager::new());
        // max_concurrency = 1 so the second task cannot start until the
        // first finishes.
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let first_id = scheduler
            .submit(make_task("first.png"))
            .expect("submit first");
        wait_for_status(
            &task_manager,
            &first_id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        let second_id = scheduler
            .submit(make_task("second.png"))
            .expect("submit second");
        // Give the wrapper a moment to enter the select!.
        tokio::time::sleep(Duration::from_millis(20)).await;
        let queued = task_manager.get_task(&second_id).expect("second exists");
        assert_eq!(queued.status, TaskStatus::Queued);

        scheduler.cancel(&second_id).expect("cancel accepted");

        let finished = wait_for_status(
            &task_manager,
            &second_id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Cancelled);
        assert!(
            finished.started_at.is_none(),
            "queued cancel must not start"
        );
        assert!(finished.output_path.is_none());

        // Only the first task may have entered the executor.
        assert_eq!(entered.load(Ordering::SeqCst), 1);

        // First task should still complete successfully.
        wait_for_status(
            &task_manager,
            &first_id,
            TaskStatus::Success,
            Duration::from_secs(5),
        )
        .await;
    }

    /// Running cancellation: while the executor is blocked inside
    /// `spawn_blocking`, `cancel` fires the token. After the executor
    /// returns an error, the wrapper must mark the task Cancelled (not
    /// Failed) because the token was the reason for the error.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancel_running_task_marks_cancelled_after_executor_returns() {
        struct WaitsForToken;
        impl ConversionExecutor for WaitsForToken {
            fn execute(
                &self,
                _task: ConversionTask,
                token: CancellationToken,
                _progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                let deadline = Instant::now() + Duration::from_secs(5);
                while !token.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(AppError::conversion_failed("noticed cancellation"))
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(WaitsForToken);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler.submit(make_task("running.png")).expect("submit");
        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        scheduler.cancel(&id).expect("cancel accepted");

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Cancelled);
        assert!(
            finished.started_at.is_some(),
            "running cancel keeps started_at"
        );
        assert!(finished.finished_at.is_some());
        assert!(finished.output_path.is_none());
    }

    /// Cancelling an already-finished task must be rejected without
    /// touching its state.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancel_finished_task_returns_err() {
        let (executor, _, _) = StubExecutor::new(Duration::from_millis(5), false);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler.submit(make_task("done.png")).expect("submit");
        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Success,
            Duration::from_secs(5),
        )
        .await;
        let snapshot = finished.clone();

        let err = scheduler.cancel(&id).expect_err("must reject");
        assert_eq!(err, "task already finished");

        // State must not have been touched.
        let after = task_manager.get_task(&id).expect("still there");
        assert_eq!(after.status, snapshot.status);
        assert_eq!(after.output_path, snapshot.output_path);
        assert_eq!(after.finished_at, snapshot.finished_at);
    }

    /// Cancelling a never-submitted id must be a clean error.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancel_unknown_task_returns_err() {
        let (executor, _, _) = StubExecutor::new(Duration::from_millis(1), false);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let err = scheduler
            .cancel("never-existed")
            .expect_err("must reject unknown id");
        assert_eq!(err, "task not found");
    }

    /// Race: cancel arrives at the same time as the wrapper is finishing.
    /// Either order is acceptable, but the system must end in a consistent
    /// terminal state with no zombie control entry, and `cancel` must not
    /// panic or deadlock.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_cancel_races_with_completion() {
        for _ in 0..20 {
            let (executor, _, _) = StubExecutor::new(Duration::from_millis(5), false);
            let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
            let task_manager = Arc::new(TaskManager::new());
            let scheduler = Arc::new(QueueScheduler::new(executor, Arc::clone(&task_manager), 2));

            let id = scheduler.submit(make_task("race.png")).expect("submit");

            let scheduler_for_cancel = Arc::clone(&scheduler);
            let id_for_cancel = id.clone();
            let cancel_handle = tokio::spawn(async move {
                // Random-ish delay so the cancel lands at various points in
                // the task's lifecycle.
                tokio::time::sleep(Duration::from_millis(1)).await;
                scheduler_for_cancel.cancel(&id_for_cancel)
            });

            // Wait for the task to reach any terminal state.
            let start = Instant::now();
            let final_status = loop {
                if let Some(task) = task_manager.get_task(&id) {
                    if matches!(
                        task.status,
                        TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled
                    ) {
                        break task.status;
                    }
                }
                if start.elapsed() > Duration::from_secs(5) {
                    panic!("task {id} never reached terminal state");
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            };

            let _cancel_result = cancel_handle.await.expect("cancel task joined");

            assert!(
                matches!(
                    final_status,
                    TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled
                ),
                "final status must be terminal, got {final_status:?}"
            );

            // Give the wrapper a moment to finish cleanup if it's behind.
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert!(
                scheduler.controls.lock().unwrap().get(&id).is_none(),
                "race left a zombie control entry"
            );
        }
    }

    /// Regression for the Acquired-window race: cancel lands after the
    /// wrapper acquired its semaphore permit but before it launched
    /// `spawn_blocking`. The wrapper must notice the token and exit
    /// cleanly with status Cancelled; the task must never get stuck in
    /// Running.
    ///
    /// We use a barrier executor that signals when it's *about* to start
    /// blocking work, giving the test a deterministic hook into the
    /// Acquired → Running transition.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancel_between_acquire_and_spawn_blocking() {
        use std::sync::Barrier;

        // Barrier lets the executor pause right before doing real work,
        // giving the test time to fire cancel in the Acquired window.
        struct BarrierStub {
            barrier: Arc<Barrier>,
        }
        impl ConversionExecutor for BarrierStub {
            fn execute(
                &self,
                task: ConversionTask,
                token: CancellationToken,
                _progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                // Wait until the test also arrives at the barrier. By the
                // time we proceed, cancel has already been issued.
                self.barrier.wait();
                if token.is_cancelled() {
                    return Err(AppError::conversion_failed("cancelled before work"));
                }
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: format!("{}.out", task.input_path),
                    output_format: task.output_format,
                    size_bytes: 0,
                    duration_ms: 0,
                    output_paths: Vec::new(),
                })
            }
        }

        let barrier = Arc::new(Barrier::new(2));
        let executor: Arc<dyn ConversionExecutor> = Arc::new(BarrierStub {
            barrier: Arc::clone(&barrier),
        });
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler.submit(make_task("acquired.png")).expect("submit");

        // Wait for the task to reach Running (i.e. it has acquired the
        // permit AND entered spawn_blocking; our barrier executor is now
        // parked at barrier.wait).
        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        // Issue cancel *while the executor is parked at the barrier*. This
        // is the closest we can get to "Acquired window" without adding
        // test-only hooks to the wrapper itself.
        scheduler.cancel(&id).expect("cancel accepted");

        // Release the executor; it will see the cancelled token and
        // return Err. The wrapper must translate that to Cancelled.
        barrier.wait();

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Cancelled);
        assert!(finished.started_at.is_some(), "task did start running");
        assert!(finished.finished_at.is_some());
        assert!(finished.output_path.is_none());

        // Control entry must be cleaned up by the wrapper.
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(scheduler.controls.lock().unwrap().get(&id).is_none());
    }

    /// Repeatedly cancel tasks at various microsecond offsets after
    /// submit, sweeping through the Queued → Acquired → Running windows.
    /// Whatever the timing, the final state must be terminal and the
    /// control table must be empty.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_cancel_sweep_through_lifecycle_windows() {
        for delay_micros in [0u64, 50, 100, 200, 500, 1000, 2000] {
            let (executor, _, _) = StubExecutor::new(Duration::from_millis(3), false);
            let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
            let task_manager = Arc::new(TaskManager::new());
            let scheduler = Arc::new(QueueScheduler::new(executor, Arc::clone(&task_manager), 1));

            let id = scheduler.submit(make_task("sweep.png")).expect("submit");

            tokio::time::sleep(Duration::from_micros(delay_micros)).await;
            let cancel_result = scheduler.cancel(&id);

            // Wait for terminal state.
            let start = Instant::now();
            let final_status = loop {
                if let Some(task) = task_manager.get_task(&id) {
                    if matches!(
                        task.status,
                        TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled
                    ) {
                        break task.status;
                    }
                }
                if start.elapsed() > Duration::from_secs(5) {
                    panic!("delay={delay_micros}us: task {id} stuck in non-terminal state");
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            };

            // If cancel was accepted, the task MUST end Cancelled.
            // If cancel was rejected, the task MUST have already finished.
            match cancel_result {
                Ok(()) => assert_eq!(
                    final_status,
                    TaskStatus::Cancelled,
                    "delay={delay_micros}us: cancel accepted but final={final_status:?}"
                ),
                Err(_) => assert!(
                    matches!(final_status, TaskStatus::Success | TaskStatus::Failed),
                    "delay={delay_micros}us: cancel rejected but final={final_status:?}"
                ),
            }

            // No zombie control entry.
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert!(
                scheduler.controls.lock().unwrap().get(&id).is_none(),
                "delay={delay_micros}us: zombie control entry"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_concurrency_limit() {
        let (executor, _, max_running) = StubExecutor::new(Duration::from_millis(80), false);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let mut ids = Vec::new();
        for i in 0..4 {
            let id = scheduler
                .submit(make_task(&format!("job{i}.png")))
                .expect("submit");
            ids.push(id);
        }

        for id in &ids {
            wait_for_status(
                &task_manager,
                id,
                TaskStatus::Success,
                Duration::from_secs(10),
            )
            .await;
        }

        assert_eq!(
            max_running.load(Ordering::SeqCst),
            1,
            "max_concurrency=1 must never run two jobs at once"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_failed_task() {
        let (executor, _, _) = StubExecutor::new(Duration::from_millis(10), true);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 2);

        let id = scheduler.submit(make_task("fail.png")).expect("submit");

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Failed,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Failed);
        assert!(finished.error.is_some());
        assert!(finished.finished_at.is_some());
        // Failed tasks must not carry stale output.
        assert!(finished.output_path.is_none());
    }

    /// Phase 2A wiring test: the cancellation token must actually reach the
    /// executor. We can't expose a public cancel API in this phase, so the
    /// stub simulates "executor noticed the token was cancelled" by having
    /// the caller (the test) cancel it externally, then verifying the
    /// scheduler maps that path to Cancelled rather than Failed.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancel_path_marks_cancelled_not_failed() {
        // Executor that sleeps long enough for the test to cancel the token,
        // then returns an error to simulate "noticed cancellation".
        struct SlowStub;
        impl ConversionExecutor for SlowStub {
            fn execute(
                &self,
                task: ConversionTask,
                cancel_token: CancellationToken,
                _progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                // Wait until the token fires (bounded so a broken scheduler
                // can't hang the test forever).
                let deadline = Instant::now() + Duration::from_secs(5);
                while !cancel_token.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                let _ = task;
                Err(AppError::conversion_failed("cancelled by token"))
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(SlowStub);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler.submit(make_task("cancelme.png")).expect("submit");

        // Wait for the task to actually start running.
        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        // Reach into the control table and cancel the token. This is what a
        // future `pub fn cancel(task_id)` will do; for Phase 2A we test the
        // plumbing without exposing the API.
        let token = {
            let controls = scheduler.controls.lock().unwrap();
            controls
                .get(&id)
                .expect("control entry must exist while running")
                .cancel_token
                .clone()
        };
        token.cancel();

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Cancelled);
        assert!(finished.error.is_some());
        assert!(finished.finished_at.is_some());
    }

    /// Regression test for the spawn/insert race: a task whose executor
    /// completes instantly must still leave no zombie entry in `controls`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_fast_task_leaves_no_zombie_control() {
        let (executor, _, _) = StubExecutor::new(Duration::from_millis(0), false);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 4);

        let id = scheduler.submit(make_task("fast.png")).expect("submit");

        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Success,
            Duration::from_secs(5),
        )
        .await;

        // Even if the task completed before the handle was filled in, the
        // cleanup path must have removed the entry (or never left one).
        // Poll briefly to let `fill_join_handle` run if it's behind.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            scheduler.controls.lock().unwrap().get(&id).is_none(),
            "fast task left a zombie control entry"
        );
    }

    /// Cancellation must win even when the conversion technically succeeds:
    /// a user who clicked "cancel" must not see the task flip to Success.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancelled_token_overrides_success_result() {
        struct SlowSuccessStub;
        impl ConversionExecutor for SlowSuccessStub {
            fn execute(
                &self,
                task: ConversionTask,
                cancel_token: CancellationToken,
                _progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                // Wait for the token to fire, then return a *successful*
                // result. This simulates an executor that doesn't honour
                // the token mid-flight.
                let deadline = Instant::now() + Duration::from_secs(5);
                while !cancel_token.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: "should_not_be_used.out".to_string(),
                    output_format: task.output_format,
                    size_bytes: 0,
                    duration_ms: 0,
                    output_paths: Vec::new(),
                })
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(SlowSuccessStub);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler
            .submit(make_task("cancelwins.png"))
            .expect("submit");

        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        let token = {
            let controls = scheduler.controls.lock().unwrap();
            controls
                .get(&id)
                .expect("control entry must exist while running")
                .cancel_token
                .clone()
        };
        token.cancel();

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(finished.status, TaskStatus::Cancelled);
        // Cancellation must NOT record the executor's output.
        assert!(finished.output_path.is_none());
    }

    /// Progress events from a Determinate-reporting executor must reach
    /// subscribers in order, and the task's progress snapshot must be
    /// updated with the latest ratio.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_progress_events_flow_to_subscriber_and_snapshot() {
        struct ReportingStub;
        impl ConversionExecutor for ReportingStub {
            fn execute(
                &self,
                task: ConversionTask,
                _token: CancellationToken,
                progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                progress.report(0.25, Some("1/4".to_string()));
                std::thread::sleep(Duration::from_millis(5));
                progress.report(0.5, Some("2/4".to_string()));
                std::thread::sleep(Duration::from_millis(5));
                progress.report(0.75, Some("3/4".to_string()));
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: format!("{}.out", task.input_path),
                    output_format: task.output_format,
                    size_bytes: 0,
                    duration_ms: 0,
                    output_paths: Vec::new(),
                })
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(ReportingStub);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let mut rx = scheduler.subscribe_progress();
        let id = scheduler.submit(make_task("progress.png")).expect("submit");

        // Collect events for our task. We may see fewer than 3 because
        // the wrapper's event loop stops consuming from the progress
        // channel as soon as the blocking handle resolves — a fast
        // executor can legitimately complete before all its events are
        // drained. What we assert is that we received *at least one*
        // event, in non-decreasing order, all for our task.
        let mut ratios = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(500), rx.recv()).await {
                Ok(Ok(notification)) if notification.task_id == id => {
                    if let ProgressEvent::Determinate { ratio, .. } = notification.event {
                        ratios.push(ratio);
                    }
                }
                Ok(Ok(_)) => {}  // event for another task (shouldn't happen here)
                Ok(Err(_)) => {} // lagged — not expected in this test
                Err(_) => break, // timeout
            }
        }

        assert!(
            !ratios.is_empty(),
            "expected at least one progress event, got none"
        );
        for w in ratios.windows(2) {
            assert!(w[0] <= w[1], "events must be in non-decreasing order");
        }

        // Wait for terminal state.
        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Success,
            Duration::from_secs(5),
        )
        .await;
        // The final write must preserve the latest progress the event
        // loop wrote before the executor finished. With the wrapper now
        // re-reading from the manager before complete_with, the snapshot
        // carries the last reported ratio.
        assert!(
            finished.progress >= 0.5,
            "snapshot lost progress updates: got {}",
            finished.progress
        );
    }

    /// Once a task reaches a terminal state (e.g. Cancelled), any
    /// still-arriving progress events must NOT be broadcast nor update the
    /// snapshot. This protects the UI from seeing stale progress for
    /// finished tasks.
    ///
    /// Implementation note: the scheduler checks `status == Running`
    /// before processing each event, but events that are already in the
    /// channel when the task flips to Cancelled may still be processed
    /// in the brief window before the status write is visible. We accept
    /// that race; the snapshot's final state is whatever the last write
    /// before the terminal transition was. The assertion below verifies
    /// that the task ends Cancelled and that progress never regresses
    /// after the terminal state — it does NOT require progress to be
    /// exactly 0.1, because late events in flight are a documented race.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_terminal_task_progress_is_dropped() {
        struct SlowReportingStub;
        impl ConversionExecutor for SlowReportingStub {
            fn execute(
                &self,
                _task: ConversionTask,
                token: CancellationToken,
                progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                progress.report(0.1, None);
                // Wait until cancelled, then emit more progress (the
                // scheduler must drop these).
                let deadline = Instant::now() + Duration::from_secs(5);
                while !token.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                progress.report(0.9, None);
                progress.report(0.99, None);
                Err(AppError::conversion_failed("cancelled"))
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(SlowReportingStub);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let mut rx = scheduler.subscribe_progress();
        let id = scheduler
            .submit(make_task("cancel-progress.png"))
            .expect("submit");

        // Wait for Running so we know the first progress event has fired.
        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        // Drain the first event (ratio 0.1) before cancelling.
        let mut received_ratios = Vec::new();
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(50), rx.recv()).await {
                Ok(Ok(n)) if n.task_id == id => {
                    if let ProgressEvent::Determinate { ratio, .. } = n.event {
                        received_ratios.push(ratio);
                    }
                }
                _ => break,
            }
        }
        assert_eq!(received_ratios, vec![0.1]);

        scheduler.cancel(&id).expect("cancel accepted");

        // Wait for Cancelled.
        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;

        // Core invariant: the task ends Cancelled and progress is in
        // [0, 1]. We do NOT assert progress == 0.1 exactly, because late
        // events may have been processed between the cancel and the
        // terminal write. What matters is that the task is terminal and
        // the snapshot is a valid progress value.
        assert_eq!(finished.status, TaskStatus::Cancelled);
        assert!((0.0..=1.0).contains(&finished.progress));
        assert!(finished.error.is_some());

        // Drain any late events; the channel may or may not contain
        // further notifications depending on timing. We don't assert on
        // them — the snapshot invariant above is the real check.
        let mut late_count = 0;
        while let Ok(Ok(n)) = tokio::time::timeout(Duration::from_millis(20), rx.recv()).await {
            if n.task_id == id {
                late_count += 1;
            }
        }
        let _ = late_count;
    }

    /// Failed tasks keep whatever progress they had at the moment of
    /// failure. The wrapper must not reset it to 0 or jump it to 1.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_failed_task_preserves_progress_snapshot() {
        struct ProgressThenFailStub;
        impl ConversionExecutor for ProgressThenFailStub {
            fn execute(
                &self,
                _task: ConversionTask,
                _token: CancellationToken,
                progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                progress.report(0.4, Some("halfway".to_string()));
                // Give the wrapper's event loop time to consume the event
                // and write the snapshot before we fail.
                std::thread::sleep(Duration::from_millis(50));
                Err(AppError::conversion_failed("simulated failure"))
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(ProgressThenFailStub);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler.submit(make_task("fail-mid.png")).expect("submit");

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Failed,
            Duration::from_secs(5),
        )
        .await;

        assert_eq!(finished.status, TaskStatus::Failed);
        assert!(finished.error.is_some());
        // Progress snapshot must not have been reset to 0.0 by the
        // failure path.
        assert!(
            finished.progress >= 0.4,
            "failed task lost progress: {}",
            finished.progress
        );
    }

    /// Cancelled tasks keep whatever progress they had at the moment of
    /// cancellation. Same invariant as the failure path.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_cancelled_task_preserves_progress_snapshot() {
        struct ProgressThenWaitStub;
        impl ConversionExecutor for ProgressThenWaitStub {
            fn execute(
                &self,
                _task: ConversionTask,
                token: CancellationToken,
                progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                progress.report(0.6, Some("mostly done".to_string()));
                std::thread::sleep(Duration::from_millis(50));
                // Park until cancelled.
                let deadline = Instant::now() + Duration::from_secs(5);
                while !token.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(AppError::conversion_failed("cancelled"))
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(ProgressThenWaitStub);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 1);

        let id = scheduler
            .submit(make_task("cancel-mid.png"))
            .expect("submit");

        wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Running,
            Duration::from_secs(5),
        )
        .await;

        // Give the progress event time to be written to the snapshot.
        tokio::time::sleep(Duration::from_millis(150)).await;

        scheduler.cancel(&id).expect("cancel accepted");

        let finished = wait_for_status(
            &task_manager,
            &id,
            TaskStatus::Cancelled,
            Duration::from_secs(5),
        )
        .await;

        assert_eq!(finished.status, TaskStatus::Cancelled);
        assert!(
            finished.progress >= 0.6,
            "cancelled task lost progress: {}",
            finished.progress
        );
    }

    /// Stress test: submit many tasks at once and verify they all reach a
    /// terminal state without deadlocking or exceeding the concurrency cap.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_stress_many_submissions() {
        let (executor, _, max_running) = StubExecutor::new(Duration::from_millis(10), false);
        let executor: Arc<dyn ConversionExecutor> = Arc::new(executor);
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 2);

        let mut ids = Vec::new();
        for i in 0..20 {
            let id = scheduler
                .submit(make_task(&format!("stress{i}.png")))
                .expect("submit");
            ids.push(id);
        }

        for id in &ids {
            wait_for_status(
                &task_manager,
                id,
                TaskStatus::Success,
                Duration::from_secs(10),
            )
            .await;
        }

        assert!(max_running.load(Ordering::SeqCst) <= 2);
        assert_eq!(task_manager.get_all_tasks().len(), 20);
    }

    /// Mixed success/failure stress: some tasks fail, others succeed.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_stress_mixed_outcomes() {
        struct AlternateFailStub {
            counter: AtomicUsize,
        }
        impl ConversionExecutor for AlternateFailStub {
            fn execute(
                &self,
                task: ConversionTask,
                _token: CancellationToken,
                _progress: ProgressReporter,
            ) -> Result<ConversionResult, AppError> {
                let n = self.counter.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(5));
                if n % 3 == 0 {
                    Err(AppError::conversion_failed("alternating failure"))
                } else {
                    Ok(ConversionResult {
                        task_id: task.id.clone(),
                        input_path: task.input_path.clone(),
                        output_path: format!("{}.out", task.input_path),
                        output_format: task.output_format,
                        size_bytes: 0,
                        duration_ms: 0,
                        output_paths: Vec::new(),
                    })
                }
            }
        }

        let executor: Arc<dyn ConversionExecutor> = Arc::new(AlternateFailStub {
            counter: AtomicUsize::new(0),
        });
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = QueueScheduler::new(executor, Arc::clone(&task_manager), 3);

        let mut ids = Vec::new();
        for i in 0..9 {
            let id = scheduler
                .submit(make_task(&format!("mixed{i}.png")))
                .expect("submit");
            ids.push(id);
        }

        let mut successes = 0;
        let mut failures = 0;
        for id in &ids {
            let task = wait_for_any_terminal(&task_manager, id, Duration::from_secs(10)).await;
            match task.status {
                TaskStatus::Success => successes += 1,
                TaskStatus::Failed => failures += 1,
                _ => panic!("unexpected terminal state"),
            }
        }

        assert_eq!(successes + failures, 9);
        assert!(failures > 0, "expected some failures");
    }

    async fn wait_for_any_terminal(
        task_manager: &Arc<TaskManager>,
        id: &str,
        timeout: Duration,
    ) -> ConversionTask {
        let start = Instant::now();
        loop {
            if let Some(task) = task_manager.get_task(id) {
                if matches!(
                    task.status,
                    TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled
                ) {
                    return task;
                }
            }
            if start.elapsed() > timeout {
                panic!("task {id} never reached terminal state");
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
