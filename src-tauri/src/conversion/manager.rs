use super::formats::FileFormat;
use super::progress::ProgressReporter;
use super::registry::ConversionRegistry;
use super::result::ConversionResult;
use super::task::ConversionTask;
use crate::errors::AppError;
use tokio_util::sync::CancellationToken;

/// Decides *which* converter handles a job and runs it.
///
/// The UI never calls a concrete converter directly; it hands a task to the
/// manager and lets the registry resolve the implementation. This is what lets
/// us add MP4 -> WEBM later without touching any UI code.
#[derive(Default)]
pub struct ConverterManager {
    registry: ConversionRegistry,
}

impl ConverterManager {
    pub fn new() -> Self {
        Self {
            registry: ConversionRegistry::with_defaults(),
        }
    }

    pub fn available_targets(&self, input: &FileFormat) -> Vec<FileFormat> {
        self.registry.available_targets(input)
    }

    pub fn convert(&self, task: &ConversionTask) -> Result<ConversionResult, AppError> {
        self.convert_with_progress(
            task,
            &ProgressReporter::discarding(),
            &CancellationToken::new(),
        )
    }

    /// Convert with a progress reporter and cancellation token. Used by
    /// the queue scheduler; the legacy `convert` is retained for callers
    /// that don't have a reporter (e.g. direct Tauri command invocations).
    pub fn convert_with_progress(
        &self,
        task: &ConversionTask,
        progress: &ProgressReporter,
        cancel_token: &CancellationToken,
    ) -> Result<ConversionResult, AppError> {
        if !self
            .registry
            .can_convert(&task.input_format, &task.output_format)
        {
            return Err(AppError::target_unsupported(
                task.input_format,
                task.output_format,
            ));
        }
        for converter in self.registry.converters() {
            if converter.can_convert(&task.input_format, &task.output_format) {
                log::debug!(
                    "resolved converter '{}' for {} -> {}",
                    converter.id(),
                    task.input_format,
                    task.output_format
                );
                return converter.convert_with_progress(task, progress, cancel_token);
            }
        }
        Err(AppError::target_unsupported(
            task.input_format,
            task.output_format,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_routes_png_to_jpg_through_the_image_converter() {
        let manager = ConverterManager::new();
        assert_eq!(manager.available_targets(&FileFormat::Png).len(), 5);

        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("x.png");
        let img: image::RgbaImage =
            image::ImageBuffer::from_fn(2, 2, |_, _| image::Rgba([200u8, 100, 50, 255]));
        img.save(&input).unwrap();

        let task = ConversionTask::new(
            input.to_string_lossy().to_string(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        let result = manager.convert(&task).unwrap();
        assert!(std::path::Path::new(&result.output_path).exists());
    }

    #[test]
    fn manager_rejects_unsupported_pair() {
        let manager = ConverterManager::new();
        let task = ConversionTask::new(
            "C:/x/a.png".into(),
            FileFormat::Png,
            FileFormat::Png,
        );
        let err = manager.convert(&task).unwrap_err();
        assert_eq!(err.code, "targetUnsupported");
    }
}
