use crate::conversion::formats::FileFormat;
use crate::conversion::manager::ConverterManager;
use crate::conversion::result::ConversionResult;
use crate::conversion::task::ConversionTask;
use crate::errors::AppError;
use crate::files::detector::FileDetector;
use crate::pdf::PdfQuality;
use serde::Deserialize;
use std::sync::Arc;
use tauri::Manager;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertRequest {
    pub input_path: String,
    pub output_format: FileFormat,
    /// PDF-only: page range spec (e.g. "1-3,5"); omitted = all pages.
    #[serde(default)]
    pub page_range: Option<String>,
    /// PDF-only: render quality (standard = 150 dpi, high = 300 dpi).
    #[serde(default)]
    pub quality: Option<PdfQuality>,
}

/// Run one conversion. The input format is re-detected on the backend rather
/// than trusted from the frontend, and the heavy work happens on a blocking
/// thread so the UI stays responsive.
#[tauri::command]
pub async fn convert_file(
    app: tauri::AppHandle,
    request: ConvertRequest,
) -> Result<ConversionResult, AppError> {
    let manager = app
        .state::<Arc<ConverterManager>>()
        .inner()
        .clone();

    tauri::async_runtime::spawn_blocking(move || {
        let input_path = request.input_path.clone();
        let output_format = request.output_format;

        let detected = FileDetector::new().detect(&input_path)?;
        let input_format = detected.format.ok_or_else(|| {
            AppError::unsupported_format(format!(
                "no converter available for {:?} (extension .{})",
                detected.category, detected.extension
            ))
        })?;

        let task = ConversionTask::with_options(
            input_path,
            input_format,
            output_format,
            request.page_range,
            request.quality,
        );

        log::info!(
            "conversion started: task={} file={} {} -> {}",
            task.id,
            task.input_name,
            input_format,
            output_format
        );

        let result = manager.convert(&task)?;

        log::info!(
            "conversion success: task={} {} -> {} in {} ms -> {}",
            task.id,
            task.input_name,
            output_format,
            result.duration_ms,
            result.output_path
        );

        Ok(result)
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}
