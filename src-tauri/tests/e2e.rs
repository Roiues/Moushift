//! End-to-end tests exercising the same pipeline the Tauri commands run:
//! detect the input file -> build a task -> resolve through the
//! ConverterManager -> write via OutputManager.

use image::{DynamicImage, GenericImageView, ImageBuffer, ImageFormat, Rgba};
use moushift_lib::conversion::formats::FileFormat;
use moushift_lib::conversion::manager::ConverterManager;
use moushift_lib::conversion::result::ConversionResult;
use moushift_lib::conversion::task::ConversionTask;
use moushift_lib::files::detector::FileDetector;
use moushift_lib::pdf::runtime;
use std::path::Path;
use tempfile::tempdir;

fn write_fixture(dir: &Path, name: &str, fmt: ImageFormat) -> std::path::PathBuf {
    let path = dir.join(name);
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(6, 6, |x, y| {
        Rgba([(x * 40) as u8, (y * 40) as u8, 150, 255])
    });
    let out: DynamicImage = if fmt == ImageFormat::Jpeg {
        DynamicImage::ImageRgba8(img).to_rgb8().into()
    } else {
        img.into()
    };
    out.save_with_format(&path, fmt).expect("fixture saved");
    path
}

fn convert(input: &Path, output_format: FileFormat) -> ConversionResult {
    let detected = FileDetector::new()
        .detect(&input.to_string_lossy())
        .expect("file detected");
    let input_format = detected.format.expect("input format resolved by detector");
    let task = ConversionTask::new(
        input.to_string_lossy().to_string(),
        input_format,
        output_format,
    );
    ConverterManager::new()
        .convert(&task)
        .expect("conversion ok")
}

fn decode(path: &str) -> DynamicImage {
    image::ImageReader::open(path)
        .expect("output readable")
        .decode()
        .expect("output decodes")
}

/// Minimal valid PDF with `pages` pages (blank, each 300x200pt).
fn write_pdf(dir: &Path, name: &str, pages: u32) -> std::path::PathBuf {
    let mut body = String::from("%PDF-1.4\n");
    let mut offsets: Vec<usize> = vec![0];
    let next = |body: &mut String, text: String, offsets: &mut Vec<usize>| -> usize {
        let num = offsets.len();
        offsets.push(body.len());
        body.push_str(&format!("{} 0 obj\n{}endobj\n", num, text));
        num
    };
    for _ in 0..pages {
        let parent = pages + 1;
        next(
            &mut body,
            format!(
                "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 300 200] >>",
                parent
            ),
            &mut offsets,
        );
    }
    let kids = (1..=pages)
        .map(|p| format!("{} 0 R", p))
        .collect::<Vec<_>>()
        .join(" ");
    let pages_id = next(
        &mut body,
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids, pages),
        &mut offsets,
    );
    let root_id = next(
        &mut body,
        format!("<< /Type /Catalog /Pages {} 0 R >>", pages_id),
        &mut offsets,
    );
    let xref_offset = body.len();
    let total = offsets.len();
    body.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", total));
    for num in 1..total {
        body.push_str(&format!("{:010} 00000 n \n", offsets[num]));
    }
    body.push_str(&format!(
        "trailer\n<< /Size {} /Root {} 0 R >>\nstartxref\n{}\n%%EOF\n",
        total, root_id, xref_offset
    ));
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    path
}

#[test]
fn png_to_jpg_round_trip_via_command_pipeline() {
    let dir = tempdir().unwrap();
    let png = write_fixture(dir.path(), "photo.png", ImageFormat::Png);

    // PNG -> JPG
    let jpg_result = convert(&png, FileFormat::Jpg);
    assert!(
        jpg_result.output_path.ends_with("photo.jpg"),
        "{}",
        jpg_result.output_path
    );
    let jpg = Path::new(&jpg_result.output_path);
    assert!(jpg.exists());
    assert_eq!(decode(&jpg_result.output_path).dimensions(), (6, 6));

    // Original PNG must be byte-identical (never overwritten).
    let original_bytes = std::fs::read(&png).unwrap();
    let detected_after = FileDetector::new().detect(&png.to_string_lossy()).unwrap();
    assert_eq!(detected_after.format, Some(FileFormat::Png));
    assert_eq!(std::fs::read(&png).unwrap(), original_bytes);

    // JPG -> PNG (back)
    let png_result = convert(jpg, FileFormat::Png);
    assert!(png_result.output_path.ends_with("photo (1).png"));
    assert_eq!(decode(&png_result.output_path).dimensions(), (6, 6));
}

#[test]
fn webp_to_png_via_command_pipeline() {
    let dir = tempdir().unwrap();
    let webp = write_fixture(dir.path(), "art.webp", ImageFormat::WebP);
    let result = convert(&webp, FileFormat::Png);
    assert!(result.output_path.ends_with("art.png"));
    assert_eq!(decode(&result.output_path).dimensions(), (6, 6));
}

#[test]
fn bmp_to_jpeg_via_command_pipeline() {
    let dir = tempdir().unwrap();
    let bmp = write_fixture(dir.path(), "scan.bmp", ImageFormat::Bmp);
    let result = convert(&bmp, FileFormat::Jpeg);
    assert!(result.output_path.ends_with("scan.jpeg"));
    assert_eq!(decode(&result.output_path).dimensions(), (6, 6));
}

#[test]
fn fake_pdf_is_rejected_at_detection() {
    let dir = tempdir().unwrap();
    let pdf = dir.path().join("doc.pdf");
    std::fs::write(&pdf, b"plain text pretending to be a pdf").unwrap();
    let err = FileDetector::new()
        .detect(&pdf.to_string_lossy())
        .unwrap_err();
    assert_eq!(err.code, "invalidPdf");
}

#[test]
fn pdf_to_png_via_command_pipeline() {
    let dir = tempdir().unwrap();
    let pdf = write_pdf(dir.path(), "report.pdf", 3);
    let detected = FileDetector::new().detect(&pdf.to_string_lossy()).unwrap();
    assert_eq!(detected.format, Some(FileFormat::Pdf));
    assert!(detected.is_supported);

    if runtime::pdfium().is_err() {
        eprintln!("pdfium runtime unavailable; skipping render assertions");
        return;
    }
    let task = ConversionTask::new(
        pdf.to_string_lossy().to_string(),
        FileFormat::Pdf,
        FileFormat::Png,
    );
    let result = ConverterManager::new().convert(&task).unwrap();
    assert_eq!(result.output_paths.len(), 3);
    for path in &result.output_paths {
        assert!(Path::new(path).exists());
        let _ = decode(path);
    }
    // Repeating must not overwrite.
    let again = ConverterManager::new().convert(&task).unwrap();
    assert!(again.output_paths.iter().any(|p| p.contains("(1)")));
}

#[test]
fn image_to_pdf_via_command_pipeline() {
    let dir = tempdir().unwrap();
    let png = write_fixture(dir.path(), "photo.png", ImageFormat::Png);
    let result = convert(&png, FileFormat::Pdf);
    assert!(result.output_path.ends_with("photo.pdf"));
    assert_eq!(result.output_paths.len(), 1);
    if runtime::pdfium().is_err() {
        eprintln!("pdfium runtime unavailable; skipping page-count assertion");
        return;
    }
    assert_eq!(
        moushift_lib::pdf::renderer::page_count(Path::new(&result.output_path)).unwrap(),
        1
    );
}
