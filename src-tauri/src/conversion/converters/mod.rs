pub mod image_converter;
pub mod pdf_converter;

use super::formats::FileFormat;
use super::progress::ProgressReporter;
use super::result::ConversionResult;
use super::task::ConversionTask;
use crate::errors::AppError;
use tokio_util::sync::CancellationToken;

/// Uniform abstraction over every file converter.
///
/// A converter declares which input formats it accepts and which target
/// formats each input can become. The [`super::registry::ConversionRegistry`]
/// aggregates those capabilities and the [`super::manager::ConverterManager`]
/// picks the right converter for a given job.
///
/// New converters (PDF, Office, Audio, Video, Archive, OCR) implement this
/// trait and register themselves; no UI code changes are required.
pub trait Converter: Send + Sync {
    /// Stable identifier, e.g. `"image"`, `"pdf"`, `"video"`.
    fn id(&self) -> &'static str;

    fn can_convert(&self, input: &FileFormat, output: &FileFormat) -> bool;

    /// Target formats supported for the given input format.
    fn available_targets(&self, input: &FileFormat) -> Vec<FileFormat>;

    /// Convert without progress reporting or cancellation. This is the
    /// legacy entry point used by existing call sites (e.g. Tauri commands)
    /// that don't have a [`ProgressReporter`] to hand in. Default
    /// implementation delegates to [`Converter::convert_with_progress`]
    /// with a discarding reporter and a never-cancelled token.
    fn convert(&self, task: &ConversionTask) -> Result<ConversionResult, AppError> {
        self.convert_with_progress(
            task,
            &ProgressReporter::discarding(),
            &CancellationToken::new(),
        )
    }

    /// Convert with progress reporting and cooperative cancellation.
    /// Converters that can measure their work (multi-page PDF rendering)
    /// should emit determinate events and check the token between units
    /// of work; converters that can't (single-shot image transcode) can
    /// rely on the token being checked before/after the call by the
    /// caller.
    fn convert_with_progress(
        &self,
        task: &ConversionTask,
        progress: &ProgressReporter,
        cancel_token: &CancellationToken,
    ) -> Result<ConversionResult, AppError>;
}
