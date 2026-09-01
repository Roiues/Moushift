use super::formats::FileFormat;
use crate::pdf::PdfQuality;
use serde::{Deserialize, Serialize};

/// Lifecycle of a conversion task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Pending,
    Converting,
    Success,
    Failed,
}

/// A single conversion job. Even though V0.1 only runs one at a time, tasks
/// are first-class so batching later does not require a UI rewrite.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionTask {
    pub id: String,
    pub input_path: String,
    pub input_name: String,
    pub input_format: FileFormat,
    pub output_format: FileFormat,
    pub output_path: Option<String>,
    pub status: TaskStatus,
    /// 0.0 ..= 1.0. V0.1 converters report coarse progress; kept for batch UI.
    pub progress: f32,
    pub error: Option<String>,
    /// PDF-only: page range spec (e.g. "1-3,5"); empty = all pages.
    #[serde(default)]
    pub page_range: Option<String>,
    /// PDF-only: render quality (150 / 300 dpi).
    #[serde(default)]
    pub quality: Option<PdfQuality>,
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
            status: TaskStatus::Pending,
            progress: 0.0,
            error: None,
            page_range,
            quality,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_task_starts_pending_with_unique_id() {
        let a = ConversionTask::new("C:/x/photo.png".into(), FileFormat::Png, FileFormat::Jpg);
        let b = ConversionTask::new("C:/x/photo.png".into(), FileFormat::Png, FileFormat::Jpg);
        assert_eq!(a.input_name, "photo.png");
        assert_eq!(a.status, TaskStatus::Pending);
        assert_eq!(a.progress, 0.0);
        assert_ne!(a.id, b.id);
    }
}
