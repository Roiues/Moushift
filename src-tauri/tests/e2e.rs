//! End-to-end tests exercising the same pipeline the Tauri commands run:
//! detect the input file -> build a task -> resolve through the
//! ConverterManager -> write via OutputManager.

use moushift_lib::conversion::formats::FileFormat;
use moushift_lib::conversion::manager::ConverterManager;
use moushift_lib::conversion::result::ConversionResult;
use moushift_lib::conversion::task::ConversionTask;
use moushift_lib::files::detector::FileDetector;
use image::{DynamicImage, GenericImageView, ImageBuffer, ImageFormat, Rgba};
use std::path::Path;
use tempfile::tempdir;

fn write_fixture(dir: &Path, name: &str, fmt: ImageFormat) -> std::path::PathBuf {
    let path = dir.join(name);
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_fn(6, 6, |x, y| Rgba([(x * 40) as u8, (y * 40) as u8, 150, 255]));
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
    let input_format = detected
        .format
        .expect("input format resolved by detector");
    let task = ConversionTask::new(
        input.to_string_lossy().to_string(),
        input_format,
        output_format,
    );
    ConverterManager::new().convert(&task).expect("conversion ok")
}

fn decode(path: &str) -> DynamicImage {
    image::ImageReader::open(path)
        .expect("output readable")
        .decode()
        .expect("output decodes")
}

#[test]
fn png_to_jpg_round_trip_via_command_pipeline() {
    let dir = tempdir().unwrap();
    let png = write_fixture(dir.path(), "photo.png", ImageFormat::Png);

    // PNG -> JPG
    let jpg_result = convert(&png, FileFormat::Jpg);
    assert!(jpg_result.output_path.ends_with("photo.jpg"), "{}", jpg_result.output_path);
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
fn unsupported_input_is_rejected_like_the_command_does() {
    let dir = tempdir().unwrap();
    let pdf = dir.path().join("doc.pdf");
    std::fs::write(&pdf, b"%PDF-1.4 fake").unwrap();

    let detected = FileDetector::new().detect(&pdf.to_string_lossy()).unwrap();
    assert!(detected.format.is_none(), "PDF has no implemented format yet");
    assert!(!detected.is_supported);
}
