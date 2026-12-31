use crate::conversion::formats::FileFormat;
use crate::errors::AppError;
use crate::files::detector::FileDetector;
use crate::files::output::OutputManager;
use crate::pdf::{creator, extractor, merger, rotator, splitter};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Result of a PDF tool operation, returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToolResult {
    /// Primary output (first file for multi-file results).
    pub output_path: String,
    pub size_bytes: u64,
    pub duration_ms: u64,
    /// Every file produced (e.g. split-every-page produces one per page).
    #[serde(default)]
    pub output_paths: Vec<String>,
}

fn build_result(started: Instant, paths: Vec<PathBuf>) -> PdfToolResult {
    let size_bytes: u64 = paths
        .iter()
        .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();
    let output_path = paths
        .first()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    PdfToolResult {
        output_path,
        size_bytes,
        duration_ms: started.elapsed().as_millis() as u64,
        output_paths: paths
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect(),
    }
}

fn parent_dir(path: &Path) -> Result<&Path, AppError> {
    path.parent()
        .ok_or_else(|| AppError::output_dir_not_writable(path))
}

fn stem_of(path: &Path) -> Result<String, AppError> {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .ok_or_else(|| AppError::conversion_failed("file has no base name"))
}

fn must_be_image(path: &Path) -> Result<(), AppError> {
    let detected = FileDetector::new().detect(&path.to_string_lossy())?;
    if detected.category != crate::files::detector::FileCategory::Image {
        return Err(AppError::unsupported_format(format!(
            "{} is not an image",
            path.display()
        )));
    }
    Ok(())
}

fn must_be_pdf(path: &Path) -> Result<(), AppError> {
    let detected = FileDetector::new().detect(&path.to_string_lossy())?;
    if detected.format != Some(FileFormat::Pdf) {
        return Err(AppError::unsupported_format(format!(
            "{} is not a PDF",
            path.display()
        )));
    }
    Ok(())
}

/// Create a single PDF from one or more images (one page per image, in the
/// given order). Output lands next to the first image as `{stem}.pdf` for a
/// single image or `combined.pdf` for several.
#[tauri::command]
pub async fn create_pdf_from_images(paths: Vec<String>) -> Result<PdfToolResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        if paths.is_empty() {
            return Err(AppError::pdf_create_failed("no images selected"));
        }
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        for p in &paths {
            must_be_image(p)?;
        }

        let dir = parent_dir(&paths[0])?;
        let stem = if paths.len() == 1 {
            stem_of(&paths[0])?
        } else {
            "combined".to_string()
        };
        let output = OutputManager::new().resolve_unique(dir, &format!("{}.pdf", stem))?;

        creator::create_pdf_from_images(&paths, &output)?;
        Ok(build_result(started, vec![output]))
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}

/// Merge several PDFs (in list order) into `merged.pdf`.
#[tauri::command]
pub async fn merge_pdfs(paths: Vec<String>) -> Result<PdfToolResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        if paths.len() < 2 {
            return Err(AppError::pdf_merge_failed("select at least two PDFs"));
        }
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        for p in &paths {
            must_be_pdf(p)?;
        }

        let dir = parent_dir(&paths[0])?;
        let output = OutputManager::new().resolve_unique(dir, "merged.pdf")?;
        merger::merge_pdfs(&paths, &output)?;
        Ok(build_result(started, vec![output]))
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}

/// Split a PDF either into one file per page or into a single file for a page
/// range.
#[tauri::command]
pub async fn split_pdf(
    path: String,
    mode: String,
    range: Option<String>,
) -> Result<PdfToolResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let input = PathBuf::from(&path);
        must_be_pdf(&input)?;

        match mode.as_str() {
            "every-page" => {
                let out = splitter::split_every_page(&input)?;
                Ok(build_result(started, out))
            }
            "range" => {
                let spec = range.as_deref().unwrap_or_default();
                let out = splitter::split_range(&input, spec)?;
                Ok(build_result(started, vec![out]))
            }
            other => Err(AppError::pdf_split_failed(format!(
                "unknown split mode '{}'",
                other
            ))),
        }
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}

/// Extract pages (in the user's specified order) into `{stem} - extracted.pdf`.
#[tauri::command]
pub async fn extract_pages(path: String, pages: String) -> Result<PdfToolResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let input = PathBuf::from(&path);
        must_be_pdf(&input)?;
        let out = extractor::extract_pages(&input, &pages)?;
        Ok(build_result(started, vec![out]))
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}

/// Rotate all pages (or a target range) and write `{stem} - rotated.pdf`.
#[tauri::command]
pub async fn rotate_pdf(
    path: String,
    angle: u32,
    target: String,
) -> Result<PdfToolResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let input = PathBuf::from(&path);
        must_be_pdf(&input)?;

        let dir = parent_dir(&input)?;
        let stem = stem_of(&input)?;
        let output =
            OutputManager::new().resolve_unique(dir, &format!("{} - rotated.pdf", stem))?;

        let target_spec = if target.trim().is_empty() || target == "all" {
            None
        } else {
            Some(target)
        };
        rotator::rotate_pages(&input, &output, angle as i64, target_spec.as_deref())?;
        Ok(build_result(started, vec![output]))
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}
