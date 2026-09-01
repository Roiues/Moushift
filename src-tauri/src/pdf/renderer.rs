use super::page_range::PageRange;
use super::{open_document, PdfQuality};
use crate::conversion::formats::FileFormat;
use crate::errors::AppError;
use crate::files::output::OutputManager;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ExtendedColorType};
use pdfium_render::prelude::*;
use std::path::Path;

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
    debug_assert!(
        matches!(output_format, FileFormat::Png | FileFormat::Jpg | FileFormat::Jpeg),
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

    let dir = input
        .parent()
        .ok_or_else(|| AppError::output_dir_not_writable(input))?;
    let stem = input
        .file_stem()
        .ok_or_else(|| AppError::conversion_failed("File has no base name"))?
        .to_string_lossy()
        .to_string();

    let output = OutputManager::new();
    let mut paths = Vec::with_capacity(pages.len());
    for &page_no in &pages {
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
                .encode(rgb.as_raw(), rgb.width(), rgb.height(), ExtendedColorType::Rgb8)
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
        rgb.put_pixel(x, y, image::Rgb([channel(px[0]), channel(px[1]), channel(px[2])]));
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
    fn renders_selected_page_range() {
        if runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 5);
        let out = render_pdf_to_images(
            &pdf,
            FileFormat::Png,
            PdfQuality::Standard,
            Some("2,4"),
        )
        .unwrap();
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
        let first = render_pdf_to_images(&pdf, FileFormat::Png, PdfQuality::Standard, None).unwrap();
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
        let err = render_pdf_to_images(&bad, FileFormat::Png, PdfQuality::Standard, None)
            .unwrap_err();
        assert!(err.code == "invalidPdf" || err.code == "pdfEncrypted");
    }
}
