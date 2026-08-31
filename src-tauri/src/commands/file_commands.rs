use crate::conversion::formats::FileFormat;
use crate::conversion::manager::ConverterManager;
use crate::errors::AppError;
use crate::files::detector::{DetectedFile, FileDetector};
use std::sync::Arc;

/// Detect what a file is (extension + content signatures) and report its
/// basic metadata. Returns a [`DetectedFile`] the UI renders as a card.
#[tauri::command]
pub fn inspect_file(path: String) -> Result<DetectedFile, AppError> {
    FileDetector::new().detect(&path)
}

/// Ask the conversion registry which target formats are available for an
/// input format. The UI must use this instead of hardcoding format mappings.
#[tauri::command]
pub fn available_formats(
    format: FileFormat,
    manager: tauri::State<'_, Arc<ConverterManager>>,
) -> Vec<FileFormat> {
    manager.available_targets(&format)
}
