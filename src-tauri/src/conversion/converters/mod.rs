pub mod image_converter;
pub mod pdf_converter;

use super::formats::FileFormat;
use super::result::ConversionResult;
use super::task::ConversionTask;
use crate::errors::AppError;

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

    fn convert(&self, task: &ConversionTask) -> Result<ConversionResult, AppError>;
}
