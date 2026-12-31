use super::page_range::PageRange;
use super::{open_document, PdfQuality};
use crate::conversion::formats::FileFormat;
use crate::conversion::progress::ProgressReporter;
use crate::errors::AppError;
use crate::files::output::OutputManager;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ExtendedColorType};
use pdfium_render::prelude::*;
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// Render PDF pages to raster images.
///
/// `page_range_spec` is `None` or empty for "all pages". Every page is written
/// as `{stem} - {n}.{ext}` next to the source PDF using the safe-naming
/// policy, so repeated runs never overwrite an existing file.
pub fn render_pdf_to_images(
    input: &Path,
    output_format: FileFormat,
    quality: PdfQuality,
    page_range_spec: Option<&str>,
) -> Result<Vec<std::path::PathBuf>, AppError> {
    // Legacy entry point: no progress, no cancellation. Used by direct
    // callers that don't have a reporter/token (existing tests, future
    // one-shot commands).
    render_pdf_to_images_with_output(
        input,
        output_format,
        quality,
        page_range_spec,
        None,
        &ProgressReporter::discarding(),
        &CancellationToken::new(),
    )
}

/// Render PDF pages with progress reporting and cooperative cancellation.
///
/// The renderer checks `cancel_token` before each page; if cancelled, it
/// returns an error and any pages rendered so far are left on disk (the
/// caller decides whether to clean them up — typically the task is marked
/// Cancelled and the partial outputs are discarded by the user).
///
/// After each page completes, a Determinate progress event is emitted with
/// ratio = (pages_done / total_pages).
pub fn render_pdf_to_images_with_progress(
    input: &Path,
    output_format: FileFormat,
    quality: PdfQuality,
    page_range_spec: Option<&str>,
    progress: &ProgressReporter,
    cancel_token: &CancellationToken,
) -> Result<Vec<std::path::PathBuf>, AppError> {
    render_pdf_to_images_with_output(
        input,
        output_format,
        quality,
        page_range_spec,
        None,
        progress,
        cancel_token,
    )
}

/// Full renderer entry point used by `PdfConverter`, including custom output
/// directory support.
pub fn render_pdf_to_images_with_output(
    input: &Path,
    output_format: FileFormat,
    quality: PdfQuality,
    page_range_spec: Option<&str>,
    output_directory: Option<&Path>,
    progress: &ProgressReporter,
    cancel_token: &CancellationToken,
) -> Result<Vec<std::path::PathBuf>, AppError> {
    debug_assert!(
        matches!(
            output_format,
            FileFormat::Png | FileFormat::Jpg | FileFormat::Jpeg
        ),
        "renderer only produces raster images"
    );

    let _guard = super::runtime::lock();
    let document = open_document(input)?;
    let page_count = document.pages().len() as u32;
    if page_count == 0 {
        return Err(AppError::invalid_pdf("document has no pages"));
    }

    let pages: Vec<u32> = match page_range_spec {
        Some(spec) if !spec.trim().is_empty() => PageRange::parse(spec, page_count)?,
        _ => (1..=page_count).collect(),
    };

    let scale = quality.scale_factor();
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(scale)
        .set_clear_color(PdfColor::WHITE);

    let dir = output_directory.unwrap_or_else(|| input.parent().unwrap_or_else(|| Path::new(".")));
    if !dir.is_dir() {
        return Err(AppError::output_dir_not_writable(dir));
    }
    let stem = input
        .file_stem()
        .ok_or_else(|| AppError::conversion_failed("File has no base name"))?
        .to_string_lossy()
        .to_string();

    let output = OutputManager::new();
    let total = pages.len();
    let mut paths = Vec::with_capacity(total);
    for (idx, &page_no) in pages.iter().enumerate() {
        // Cooperative cancellation: check before each page. The blocking
        // work inside `page.render_with_config` cannot be interrupted, but
        // we can at least bail between pages.
        if cancel_token.is_cancelled() {
            return Err(AppError::conversion_failed(format!(
                "cancelled after rendering {}/{} pages",
                idx, total
            )));
        }

        let page = document
            .pages()
            .get((page_no - 1) as i32)
            .map_err(|e| AppError::pdf_render_failed(e.to_string()))?;
        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| AppError::pdf_render_failed(e.to_string()))?;
        let image = bitmap
            .as_image()
            .map_err(|e| AppError::pdf_render_failed(e.to_string()))?;

        let bytes = encode_page_image(&image, output_format)?;
        let filename = format!("{} - {}.{}", stem, page_no, output_format.ext());
        let path = output.resolve_unique(dir, &filename)?;
        output.write(&path, &bytes)?;
        paths.push(path);

        // Report progress after each page. Ratio is pages_done / total.
        let done = idx + 1;
        progress.report(
            done as f32 / total as f32,
            Some(format!("{done}/{total} pages")),
        );
    }
    Ok(paths)
}

fn encode_page_image(image: &DynamicImage, output_format: FileFormat) -> Result<Vec<u8>, AppError> {
    let mut buf = std::io::Cursor::new(Vec::new());
    match output_format {
        FileFormat::Png => image
            .write_to(&mut buf, image::ImageFormat::Png)
            .map_err(|e| AppError::pdf_render_failed(e.to_string()))?,
        FileFormat::Jpg | FileFormat::Jpeg => {
            // JPEG cannot carry alpha; transparent regions become white rather
            // than black so exported pages never look broken.
            let rgb = flatten_alpha_to_white(&image.to_rgba8());
            let mut encoder = JpegEncoder::new_with_quality(&mut buf, 90);
            encoder
                .encode(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    ExtendedColorType::Rgb8,
                )
                .map_err(|e| AppError::pdf_render_failed(e.to_string()))?;
        }
        _ => return Err(AppError::pdf_render_failed("unsupported output format")),
    }
    Ok(buf.into_inner())
}

/// Composite RGBA onto a solid white background, returning RGB.
fn flatten_alpha_to_white(rgba: &image::RgbaImage) -> image::RgbImage {
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = f32::from(px[3]) / 255.0;
        let inv = 1.0 - a;
        let channel = |c: u8| (f32::from(c) * a + 255.0 * inv).round() as u8;
        rgb.put_pixel(
            x,
            y,
            image::Rgb([channel(px[0]), channel(px[1]), channel(px[2])]),
        );
    }
    rgb
}

/// Open a PDF and report how many pages it has (used by tools before they do
/// the actual lopdf-based work, and by the detector). Reuses Pdfium so error
/// codes stay consistent.
pub fn page_count(input: &Path) -> Result<u32, AppError> {
    let _guard = super::runtime::lock();
    let document = open_document(input)?;
    Ok(document.pages().len() as u32)
}

/// Validate that a PDF is loadable (not password protected / corrupt).
pub fn check_openable(input: &Path) -> Result<(), AppError> {
    page_count(input).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::runtime;
    use crate::pdf::test_helpers::write_pdf;
    use image::{GenericImageView, ImageReader};
    use tempfile::tempdir;

    #[test]
    fn renders_all_pages_of_three_page_pdf_to_png() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        let out = render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, None).unwrap();
        assert_eq!(out.len(), 3);
        let mut names: Vec<String> = out
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["report - 1.png", "report - 2.png", "report - 3.png"]
        );
        for path in &out {
            let decoded = ImageReader::open(path).unwrap().decode().unwrap();
            // 150 dpi -> scale 150/72; the 300pt page must render wider than 300px.
            assert!(decoded.dimensions().0 > 300);
        }
    }

    #[test]
    fn render_writes_to_custom_output_directory() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let input_dir = dir.path().join("input");
        let output_dir = dir.path().join("output");
        std::fs::create_dir_all(&input_dir).unwrap();
        std::fs::create_dir_all(&output_dir).unwrap();
        let pdf = write_pdf(&input_dir, "report.pdf", 2);
        let out = render_pdf_to_images_with_output(
            &pdf,
            FileFormat::Png,
            PdfQuality::Standard,
            None,
            Some(&output_dir),
            &ProgressReporter::discarding(),
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(out.len(), 2);
        assert!(out
            .iter()
            .all(|path| path.parent() == Some(output_dir.as_path())));
        assert!(input_dir.join("report - 1.png").exists() == false);
        assert!(output_dir.join("report - 1.png").exists());
        assert!(output_dir.join("report - 2.png").exists());
    }

    #[test]
    fn renders_selected_page_range() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 5);
        let out =
            render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, Some("2,4")).unwrap();
        assert_eq!(out.len(), 2);
        assert!(out[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("2.png"));
        assert!(out[1]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("4.png"));
    }

    #[test]
    fn renders_jpg_with_jpeg_magic() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "doc.pdf", 2);
        let out = render_pdf_to_images(&pdf, FileFormat::Jpg, PdfQuality::Standard, None).unwrap();
        assert_eq!(out.len(), 2);
        for path in &out {
            let bytes = std::fs::read(path).unwrap();
            assert_eq!(&bytes[0..3], &[0xFF, 0xD8, 0xFF], "JPEG magic required");
        }
    }

    #[test]
    fn repeated_runs_never_overwrite() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 1);
        let first =
            render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, None).unwrap();
        let second =
            render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, None).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert_ne!(first[0], second[0]);
        assert!(second[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("report - 1 (1).png"));
    }

    #[test]
    fn out_of_range_page_is_rejected() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        let err = render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, Some("7"))
            .unwrap_err();
        assert_eq!(err.code, "pageOutOfRange");
    }

    #[test]
    fn garbage_page_range_is_rejected() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        let err = render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, Some("abc"))
            .unwrap_err();
        assert_eq!(err.code, "invalidPageRange");
    }

    #[test]
    fn fake_pdf_returns_clean_error() {
        let dir = tempdir().unwrap();
        let bad = dir.path().join("fake.pdf");
        std::fs::write(&bad, b"%PDF-1.4 this is not a real pdf").unwrap();
        let err =
            render_pdf_to_images(&bad, FileFormat::Png, PdfQuality::Standard, None).unwrap_err();
        assert!(err.code == "invalidPdf" || err.code == "pdfEncrypted");
    }

    #[test]
    fn render_emits_progress_for_each_page() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "progress.pdf", 3);

        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let reporter = crate::conversion::progress::ProgressReporter::new_for_test(tx);
        let token = CancellationToken::new();

        let out = render_pdf_to_images_with_progress(
            &pdf,
            FileFormat::Png,
            PdfQuality::Standard,
            None,
            &reporter,
            &token,
        )
        .unwrap();
        assert_eq!(out.len(), 3);

        // Drain the channel and collect the ratios.
        let mut ratios = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let crate::conversion::progress::ProgressEvent::Determinate { ratio, .. } = event {
                ratios.push(ratio);
            }
        }
        // Expect 3 events with ratios 1/3, 2/3, 3/3.
        assert_eq!(ratios.len(), 3);
        assert!((ratios[0] - 1.0 / 3.0).abs() < 1e-6);
        assert!((ratios[1] - 2.0 / 3.0).abs() < 1e-6);
        assert!((ratios[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn render_stops_when_cancelled_between_pages() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "cancel.pdf", 5);

        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let reporter = crate::conversion::progress::ProgressReporter::new_for_test(tx);
        let token = CancellationToken::new();
        let token_for_thread = token.clone();

        // Cancel the token as soon as we see the first page's progress
        // event. That means the renderer should stop before starting page 2.
        let canceller = std::thread::spawn(move || {
            if let Some(_event) = rx.blocking_recv() {
                token_for_thread.cancel();
            }
        });

        let result = render_pdf_to_images_with_progress(
            &pdf,
            FileFormat::Png,
            PdfQuality::Standard,
            None,
            &reporter,
            &token,
        );

        canceller.join().unwrap();

        // The render must have been interrupted with a conversion_failed
        // error, and fewer than 5 pages should be on disk.
        let err = result.expect_err("render must be cancelled");
        assert_eq!(err.code, "conversionFailed");
        // AppError::conversion_failed uses a generic user-facing message;
        // the detailed "cancelled after N/M pages" reason is in the log
        // detail, not the message. Asserting on the code is enough here.

        let rendered_count = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("cancel - "))
            .count();
        assert!(
            rendered_count < 5,
            "expected fewer than 5 pages on disk, got {rendered_count}"
        );
    }
}
