use super::super::formats::FileFormat;
use super::super::progress::ProgressReporter;
use super::super::result::ConversionResult;
use super::super::task::ConversionTask;
use super::Converter;
use crate::errors::AppError;
use crate::files::output::OutputManager;
use crate::pdf::creator;
use crate::pdf::renderer;
use std::path::Path;
use std::time::Instant;

/// Format capability matrix for PDF.
///
/// PDF can be rasterized to PNG/JPG; every supported image format can become a
/// PDF page. Exposed through the `ConversionRegistry`, never hardcoded in UI.
const PDF_MATRIX: &[(&FileFormat, &[FileFormat])] = &[
    (&FileFormat::Pdf, &[FileFormat::Png, FileFormat::Jpg]),
    (&FileFormat::Png, &[FileFormat::Pdf]),
    (&FileFormat::Jpg, &[FileFormat::Pdf]),
    (&FileFormat::Jpeg, &[FileFormat::Pdf]),
    (&FileFormat::Webp, &[FileFormat::Pdf]),
    (&FileFormat::Bmp, &[FileFormat::Pdf]),
];

pub struct PdfConverter;

impl PdfConverter {
    pub fn new() -> Box<Self> {
        let converter = Self;
        for (format, _) in PDF_MATRIX {
            debug_assert!(
                !converter.available_targets(format).is_empty(),
                "no target formats registered for {}",
                format
            );
        }
        Box::new(converter)
    }
}

impl Converter for PdfConverter {
    fn id(&self) -> &'static str {
        "pdf"
    }

    fn can_convert(&self, input: &FileFormat, output: &FileFormat) -> bool {
        PDF_MATRIX
            .iter()
            .any(|(i, targets)| *i == input && targets.contains(output))
    }

    fn available_targets(&self, input: &FileFormat) -> Vec<FileFormat> {
        PDF_MATRIX
            .iter()
            .find(|(i, _)| *i == input)
            .map(|(_, targets)| targets.to_vec())
            .unwrap_or_default()
    }

    fn convert_with_progress(
        &self,
        task: &ConversionTask,
        progress: &ProgressReporter,
        cancel_token: &tokio_util::sync::CancellationToken,
    ) -> Result<ConversionResult, AppError> {
        // PDF->images goes through the renderer, which reports per-page
        // progress and honours the cancellation token between pages.
        // Image->PDF is single-shot; we emit start/end markers here.
        progress.report(0.0, Some("starting".to_string()));
        let result = self.convert_inner(task, progress, cancel_token)?;
        progress.report(1.0, Some("done".to_string()));
        Ok(result)
    }
}

impl PdfConverter {
    fn convert_inner(
        &self,
        task: &ConversionTask,
        progress: &ProgressReporter,
        cancel_token: &tokio_util::sync::CancellationToken,
    ) -> Result<ConversionResult, AppError> {
        let started = Instant::now();
        let input_path = Path::new(&task.input_path);

        match (task.input_format, task.output_format) {
            (FileFormat::Pdf, FileFormat::Png | FileFormat::Jpg | FileFormat::Jpeg) => {
                let output_directory = task.output_directory.as_deref().map(Path::new);
                let paths = renderer::render_pdf_to_images_with_output(
                    input_path,
                    task.output_format,
                    task.quality.unwrap_or_default(),
                    task.page_range.as_deref(),
                    output_directory,
                    progress,
                    cancel_token,
                )?;
                let first = paths
                    .first()
                    .ok_or_else(|| AppError::pdf_render_failed("no pages were rendered"))?;
                let size_bytes = paths
                    .iter()
                    .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
                    .sum();
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: first.to_string_lossy().to_string(),
                    output_format: task.output_format,
                    size_bytes,
                    duration_ms: started.elapsed().as_millis() as u64,
                    output_paths: paths
                        .iter()
                        .map(|p| p.to_string_lossy().to_string())
                        .collect(),
                })
            }
            (input, FileFormat::Pdf) if input != FileFormat::Pdf => {
                let output_directory = task.output_directory.as_deref().map(Path::new);
                let output = OutputManager::new().resolve_output_path_in(
                    input_path,
                    &FileFormat::Pdf,
                    output_directory,
                )?;
                creator::create_pdf_from_images(&[input_path.to_path_buf()], &output)?;
                let size_bytes = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
                Ok(ConversionResult {
                    task_id: task.id.clone(),
                    input_path: task.input_path.clone(),
                    output_path: output.to_string_lossy().to_string(),
                    output_format: FileFormat::Pdf,
                    size_bytes,
                    duration_ms: started.elapsed().as_millis() as u64,
                    output_paths: vec![output.to_string_lossy().to_string()],
                })
            }
            _ => Err(AppError::target_unsupported(
                task.input_format,
                task.output_format,
            )),
        }
    }
}
