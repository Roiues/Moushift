use crate::conversion::formats::FileFormat;
use crate::conversion::history::TaskHistoryStore;
use crate::conversion::queue_scheduler::QueueScheduler;
use crate::conversion::task::ConversionTask;
use crate::conversion::task_manager::TaskManager;
use crate::errors::AppError;
use crate::files::detector::FileDetector;
use crate::pdf::PdfQuality;
use serde::Deserialize;
use std::sync::Arc;

/// Request payload for `submit_conversion`. Mirrors the fields needed to
/// build a [`ConversionTask`] while letting the backend re-detect the
/// input format rather than trusting the frontend.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitConversionRequest {
    pub input_path: String,
    pub output_format: FileFormat,
    /// PDF-only: page range spec (e.g. "1-3,5"); omitted = all pages.
    #[serde(default)]
    pub page_range: Option<String>,
    /// PDF-only: render quality (standard = 150 dpi, high = 300 dpi).
    #[serde(default)]
    pub quality: Option<PdfQuality>,
    /// Optional custom output directory. When omitted the converter writes
    /// next to the input file (the existing behaviour).
    #[serde(default)]
    pub output_directory: Option<String>,
}

/// Submit a conversion task to the scheduler. Returns the new task id.
///
/// The task is queued immediately and will start running as soon as a
/// concurrency slot is free. Progress is streamed to subscribers via the
/// scheduler's broadcast channel (forwarded to the frontend as Tauri
/// events by the setup hook).
#[tauri::command]
pub fn submit_conversion(
    scheduler: tauri::State<'_, Arc<QueueScheduler>>,
    request: SubmitConversionRequest,
) -> Result<String, AppError> {
    // Re-detect input format on the backend; never trust the frontend.
    let detected = FileDetector::new().detect(&request.input_path)?;
    let input_format = detected.format.ok_or_else(|| {
        AppError::unsupported_format(format!(
            "no converter available for {:?} (extension .{})",
            detected.category, detected.extension
        ))
    })?;

    let task = ConversionTask::with_output_directory(
        request.input_path.clone(),
        input_format,
        request.output_format,
        request.page_range,
        request.quality,
        request.output_directory,
    );

    log::info!(
        "conversion queued: task={} file={} {} -> {}",
        task.id,
        task.input_name,
        input_format,
        request.output_format
    );

    scheduler.submit(task).map_err(AppError::internal)
}

/// Request cancellation of a queued or running task.
///
/// `Ok(())` means the cancel request was accepted, not that the task has
/// already transitioned to `Cancelled`. The frontend observes the final
/// state via [`get_conversion_task`] or the task list.
#[tauri::command]
pub fn cancel_conversion(
    scheduler: tauri::State<'_, Arc<QueueScheduler>>,
    task_id: String,
) -> Result<(), AppError> {
    log::info!("conversion cancel requested: task={}", task_id);
    scheduler.cancel(&task_id).map_err(AppError::internal)
}

/// Fetch the latest snapshot of a single task. Returns `None` if the id
/// is unknown (e.g. after a clear or a restart).
#[tauri::command]
pub fn get_conversion_task(
    task_manager: tauri::State<'_, Arc<TaskManager>>,
    task_id: String,
) -> Option<ConversionTask> {
    task_manager.get_task(&task_id)
}

/// Fetch the latest snapshot of every task the manager is holding.
/// Ordering is not guaranteed; the frontend should sort by `createdAt`.
#[tauri::command]
pub fn get_all_conversion_tasks(
    task_manager: tauri::State<'_, Arc<TaskManager>>,
) -> Vec<ConversionTask> {
    task_manager.get_all_tasks()
}

/// Load persisted terminal conversion history. History is returned separately
/// from the runtime store so callers can merge it into the task list without
/// changing TaskManager's live-state semantics.
///
/// `limit` caps the result set (newest first). The default of 100 keeps
/// startup snappy; pagination UI can call again with a higher limit later.
#[tauri::command]
pub fn get_conversion_history(
    history: tauri::State<'_, Arc<TaskHistoryStore>>,
    limit: Option<u32>,
) -> Result<Vec<ConversionTask>, AppError> {
    history.load_recent_limit(limit.unwrap_or(100) as usize)
}

/// Delete all persisted conversion history. This is a destructive action
/// intended for the Settings "clear history" button.
#[tauri::command]
pub fn clear_conversion_history(
    history: tauri::State<'_, Arc<TaskHistoryStore>>,
) -> Result<(), AppError> {
    history.clear()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversion::executor::ConversionExecutor;
    use crate::conversion::result::ConversionResult;
    use tokio_util::sync::CancellationToken;

    struct NoopExecutor;
    impl ConversionExecutor for NoopExecutor {
        fn execute(
            &self,
            task: ConversionTask,
            _token: CancellationToken,
            _progress: crate::conversion::progress::ProgressReporter,
        ) -> Result<ConversionResult, AppError> {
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

    fn build_scheduler() -> (Arc<QueueScheduler>, Arc<TaskManager>) {
        let task_manager = Arc::new(TaskManager::new());
        let scheduler = Arc::new(QueueScheduler::new(
            Arc::new(NoopExecutor),
            Arc::clone(&task_manager),
            2,
        ));
        (scheduler, task_manager)
    }

    // Note: Tauri's `State` is a thin wrapper around a managed value; in
    // unit tests we exercise the underlying scheduler/manager directly.
    // The command handlers themselves are thin and tested implicitly by
    // the e2e suite once wired into a real app.

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn submit_and_cancel_via_underlying_scheduler() {
        let (scheduler, task_manager) = build_scheduler();

        let task = ConversionTask::new(
            "x.png".to_string(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        let id = scheduler.submit(task).expect("submit");

        // Task exists in the manager.
        let snapshot = task_manager.get_task(&id).expect("task present");
        assert_eq!(snapshot.input_name, "x.png");

        // Cancel after completion must fail because the task is terminal.
        // Wait briefly for the noop executor to finish.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let t = task_manager.get_task(&id).unwrap();
            if matches!(
                t.status,
                crate::conversion::task::TaskStatus::Success
                    | crate::conversion::task::TaskStatus::Failed
                    | crate::conversion::task::TaskStatus::Cancelled
            ) {
                break;
            }
            if std::time::Instant::now() > deadline {
                panic!("task never reached terminal state");
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }

        let err = scheduler.cancel(&id).expect_err("already finished");
        assert_eq!(err, "task already finished");
    }
}
