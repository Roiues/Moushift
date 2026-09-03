use super::manager::ConverterManager;
use super::progress::ProgressReporter;
use super::result::ConversionResult;
use super::task::ConversionTask;
use crate::errors::AppError;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Executor abstraction used by [`crate::conversion::queue_scheduler::QueueScheduler`].
///
/// Decoupling the scheduler from the concrete converter keeps the scheduler
/// testable without spinning up a full [`ConverterManager`]. The
/// [`CancellationToken`] gives the scheduler a way to ask for cooperative
/// cancellation; the [`ProgressReporter`] lets the executor stream progress
/// events back. Whether the executor honours either mid-flight is up to the
/// implementation.
pub trait ConversionExecutor: Send + Sync {
    fn execute(
        &self,
        task: ConversionTask,
        cancel_token: CancellationToken,
        progress: ProgressReporter,
    ) -> Result<ConversionResult, AppError>;
}

/// Thin adapter that lets the existing [`ConverterManager`] satisfy the
/// [`ConversionExecutor`] interface without touching `manager.rs`.
pub struct ConverterManagerExecutor {
    inner: Arc<ConverterManager>,
}

impl ConverterManagerExecutor {
    pub fn new(inner: Arc<ConverterManager>) -> Self {
        Self { inner }
    }
}

impl ConversionExecutor for ConverterManagerExecutor {
    fn execute(
        &self,
        task: ConversionTask,
        cancel_token: CancellationToken,
        progress: ProgressReporter,
    ) -> Result<ConversionResult, AppError> {
        // Cooperative cancellation: check before and after the blocking
        // call. The converter itself observes the token during the work
        // (e.g. between PDF pages).
        if cancel_token.is_cancelled() {
            return Err(AppError::conversion_failed("cancelled before start"));
        }
        let result =
            self.inner
                .convert_with_progress(&task, &progress, &cancel_token)?;
        if cancel_token.is_cancelled() {
            return Err(AppError::conversion_failed("cancelled after completion"));
        }
        Ok(result)
    }
}
