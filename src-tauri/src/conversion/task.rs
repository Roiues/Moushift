use super::formats::FileFormat;
use super::result::ConversionResult;
use crate::pdf::PdfQuality;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Lifecycle of a conversion task.
///
/// V0.2 used: pending, converting, success, failed.
/// V0.3 adds: queued, running, cancelled.
/// Old "converting" maps to "running" for backward compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Pending,
    Queued,
    Running,
    Success,
    Failed,
    Cancelled,
    #[serde(rename = "converting")]
    Converting,
}

impl TaskStatus {
    /// Convert old V0.2 status to new V0.3 status for backward compatibility.
    pub fn from_v0_2(old: &TaskStatus) -> Self {
        match old {
            TaskStatus::Pending => TaskStatus::Pending,
            TaskStatus::Converting => TaskStatus::Running,
            TaskStatus::Success => TaskStatus::Success,
            TaskStatus::Failed => TaskStatus::Failed,
            _ => *old,
        }
    }
}

impl Default for TaskStatus {
    fn default() -> Self {
        TaskStatus::Pending
    }
}

/// Extended task entity for batch conversion, queuing, cancellation, retry, etc.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionTask {
    pub id: String,
    pub input_path: String,
    pub input_name: String,
    pub input_format: FileFormat,
    pub output_format: FileFormat,
    pub output_path: Option<String>,
    /// All output files produced (e.g. PDF -> multiple PNGs). Empty if only one.
    #[serde(default)]
    pub output_paths: Vec<String>,
    pub status: TaskStatus,
    /// 0.0 ..= 1.0. V0.1 converters report coarse progress; kept for batch UI.
    pub progress: f32,
    pub error: Option<String>,
    /// Unix timestamp when task was created.
    #[serde(default)]
    pub created_at: u64,
    /// Unix timestamp when task started running.
    #[serde(default)]
    pub started_at: Option<u64>,
    /// Unix timestamp when task finished (success/failed/cancelled).
    #[serde(default)]
    pub finished_at: Option<u64>,
    /// PDF-only: page range spec (e.g. "1-3,5"); empty = all pages.
    #[serde(default)]
    pub page_range: Option<String>,
    /// PDF-only: render quality (150 / 300 dpi).
    #[serde(default)]
    pub quality: Option<PdfQuality>,
    /// Optional directory for conversion outputs. `None` preserves the
    /// legacy behaviour of writing next to the input file.
    #[serde(default)]
    pub output_directory: Option<String>,
    /// Total bytes written by the conversion, if it completed successfully.
    #[serde(default)]
    pub output_size_bytes: Option<u64>,
    /// Conversion duration reported by the executor, in milliseconds.
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

impl ConversionTask {
    pub fn new(
        input_path: String,
        input_format: FileFormat,
        output_format: FileFormat,
    ) -> Self {
        Self::with_options(input_path, input_format, output_format, None, None)
    }

    pub fn with_options(
        input_path: String,
        input_format: FileFormat,
        output_format: FileFormat,
        page_range: Option<String>,
        quality: Option<PdfQuality>,
    ) -> Self {
        Self::with_output_directory(
            input_path,
            input_format,
            output_format,
            page_range,
            quality,
            None,
        )
    }

    pub fn with_output_directory(
        input_path: String,
        input_format: FileFormat,
        output_format: FileFormat,
        page_range: Option<String>,
        quality: Option<PdfQuality>,
        output_directory: Option<String>,
    ) -> Self {
        let input_name = std::path::Path::new(&input_path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| input_path.clone());

        Self {
            id: uuid::Uuid::new_v4().to_string(),
            input_path,
            input_name,
            input_format,
            output_format,
            output_path: None,
            output_paths: Vec::new(),
            status: TaskStatus::Pending,
            progress: 0.0,
            error: None,
            created_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            started_at: None,
            finished_at: None,
            page_range,
            quality,
            output_directory,
            output_size_bytes: None,
            duration_ms: None,
        }
    }

    /// Update status with time tracking.
    pub fn set_status(&mut self, status: TaskStatus) {
        match status {
            TaskStatus::Running | TaskStatus::Converting => {
                if self.started_at.is_none() {
                    self.started_at = Some(
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs(),
                    );
                }
            }
            TaskStatus::Success | TaskStatus::Failed | TaskStatus::Cancelled => {
                self.finished_at = Some(
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                );
            }
            _ => {}
        }
        self.status = status;
    }

    /// Set progress (0.0 - 1.0).
    pub fn set_progress(&mut self, progress: f32) {
        self.progress = progress.clamp(0.0, 1.0);
    }

    /// Set error and mark as failed.
    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.set_status(TaskStatus::Failed);
    }

    /// Mark the task as successfully finished and record the produced outputs.
    ///
    /// Encapsulates the "success" transition so callers (e.g. the queue
    /// scheduler) don't have to know which fields must be written together.
    ///
    /// Returns `Err` if `result.task_id` does not match this task's id —
    /// that indicates a bug in the executor (it reported a different task's
    /// result), which is an internal consistency error, not a conversion
    /// failure.
    pub fn complete_with(&mut self, result: ConversionResult) -> Result<(), String> {
        if result.task_id != self.id {
            return Err(format!(
                "result task_id {} does not match task id {}",
                result.task_id, self.id
            ));
        }
        self.output_path = Some(result.output_path);
        self.output_paths = result.output_paths;
        self.output_size_bytes = Some(result.size_bytes);
        self.duration_ms = Some(result.duration_ms);
        self.error = None;
        self.set_status(TaskStatus::Success);
        Ok(())
    }

    /// Mark the task as cancelled and record the reason in `error`.
    ///
    /// The task model does not have a separate `cancel_reason` field; the
    /// reason is stored in `error` so the UI has something to show.
    ///
    /// Calling `cancel_with` on an already-`Cancelled` task is a no-op:
    /// the first cancellation fact (reason + timestamp) is preserved.
    /// Callers like the queue scheduler may hit this when its own
    /// `mark_cancelled` races with the wrapper's cleanup path.
    pub fn cancel_with(&mut self, reason: String) {
        if self.status == TaskStatus::Cancelled {
            return;
        }
        self.error = Some(reason);
        self.set_status(TaskStatus::Cancelled);
    }

    /// Total output file count (for multi-page PDF renders).
    pub fn output_count(&self) -> usize {
        if !self.output_paths.is_empty() {
            self.output_paths.len()
        } else if self.output_path.is_some() {
            1
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_task_has_correct_fields() {
        let task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        assert_eq!(task.id.len(), 36);
        assert_eq!(task.input_name, "photo.png");
        assert_eq!(task.input_format, FileFormat::Png);
        assert_eq!(task.output_format, FileFormat::Jpg);
        assert_eq!(task.status, TaskStatus::Pending);
        assert_eq!(task.progress, 0.0);
        assert!(task.created_at > 0);
        assert!(task.started_at.is_none());
        assert!(task.finished_at.is_none());
        assert!(task.output_paths.is_empty());
    }

    #[test]
    fn status_transitions_work() {
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        assert_eq!(task.status, TaskStatus::Pending);

        task.set_status(TaskStatus::Running);
        assert_eq!(task.status, TaskStatus::Running);
        assert!(task.started_at.is_some());

        task.set_status(TaskStatus::Success);
        assert_eq!(task.status, TaskStatus::Success);
        assert!(task.finished_at.is_some());
    }

    #[test]
    fn status_cancelled_and_queued_work() {
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        task.set_status(TaskStatus::Queued);
        assert_eq!(task.status, TaskStatus::Queued);
        task.set_status(TaskStatus::Cancelled);
        assert_eq!(task.status, TaskStatus::Cancelled);
        assert!(task.finished_at.is_some());
    }

    #[test]
    fn progress_clamping_works() {
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        task.set_progress(1.5);
        assert_eq!(task.progress, 1.0);
        task.set_progress(-0.1);
        assert_eq!(task.progress, 0.0);
    }

    #[test]
    fn output_count_handles_single_and_multi_file_cases() {
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        assert_eq!(task.output_count(), 0);

        task.output_path = Some("out.jpg".into());
        assert_eq!(task.output_count(), 1);

        task.output_paths = vec!["out1.png".into(), "out2.png".into()];
        assert_eq!(task.output_count(), 2);
    }

    #[test]
    fn serialization_roundtrip_works() {
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        task.set_status(TaskStatus::Running);
        task.set_progress(0.75);
        task.set_error("Test error".to_string());

        let json = serde_json::to_string(&task).unwrap();
        let deserialized: ConversionTask = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.status, TaskStatus::Failed);
        assert_eq!(deserialized.progress, 0.75);
        assert_eq!(deserialized.error, Some("Test error".to_string()));
        assert!(deserialized.created_at > 0);
        assert!(deserialized.started_at.is_some());
        assert!(deserialized.finished_at.is_some());
    }

    #[test]
    fn v0_2_status_maps_to_v0_3() {
        assert_eq!(TaskStatus::from_v0_2(&TaskStatus::Pending), TaskStatus::Pending);
        assert_eq!(TaskStatus::from_v0_2(&TaskStatus::Converting), TaskStatus::Running);
        assert_eq!(TaskStatus::from_v0_2(&TaskStatus::Success), TaskStatus::Success);
        assert_eq!(TaskStatus::from_v0_2(&TaskStatus::Failed), TaskStatus::Failed);
    }

    #[test]
    fn cancel_with_marks_cancelled_and_records_reason() {
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        task.set_status(TaskStatus::Running);
        task.cancel_with("user requested".to_string());
        assert_eq!(task.status, TaskStatus::Cancelled);
        assert_eq!(task.error, Some("user requested".to_string()));
        assert!(task.finished_at.is_some());
    }

    #[test]
    fn complete_with_rejects_mismatched_task_id() {
        use super::super::result::ConversionResult;
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        let wrong = ConversionResult {
            task_id: "different-id".to_string(),
            input_path: task.input_path.clone(),
            output_path: "out.jpg".to_string(),
            output_format: FileFormat::Jpg,
            size_bytes: 1,
            duration_ms: 1,
            output_paths: Vec::new(),
        };
        let err = task.complete_with(wrong).expect_err("must reject");
        assert!(err.contains("does not match"));
        // The task must remain untouched when the result is rejected.
        assert_eq!(task.status, TaskStatus::Pending);
        assert!(task.output_path.is_none());
    }

    #[test]
    fn complete_with_clears_previous_error() {
        use super::super::result::ConversionResult;
        let mut task = ConversionTask::new(
            "C:/test/photo.png".into(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        task.set_error("first attempt failed".to_string());
        assert_eq!(task.status, TaskStatus::Failed);
        assert!(task.error.is_some());

        let ok = ConversionResult {
            task_id: task.id.clone(),
            input_path: task.input_path.clone(),
            output_path: "out.jpg".to_string(),
            output_format: FileFormat::Jpg,
            size_bytes: 1,
            duration_ms: 1,
            output_paths: Vec::new(),
        };
        task.complete_with(ok).expect("must accept");
        assert_eq!(task.status, TaskStatus::Success);
        assert!(task.error.is_none());
        assert_eq!(task.output_path.as_deref(), Some("out.jpg"));
    }
}
