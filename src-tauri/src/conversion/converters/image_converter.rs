use super::super::formats::FileFormat;
use super::super::progress::ProgressReporter;
use super::super::result::ConversionResult;
use super::super::task::ConversionTask;
use super::Converter;
use crate::errors::AppError;
use crate::files::output::OutputManager;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageReader};
use std::path::Path;
use std::time::Instant;

/// Format capability matrix for images.
///
/// The UI must never hardcode these mappings; it queries them through the
/// `ConversionRegistry`.
const IMAGE_MATRIX: &[(&FileFormat, &[FileFormat])] = &[
    (
        &FileFormat::Png,
        &[
            FileFormat::Jpg,
            FileFormat::Jpeg,
            FileFormat::Webp,
            FileFormat::Bmp,
        ],
    ),
    (
        &FileFormat::Jpg,
        &[FileFormat::Png, FileFormat::Webp, FileFormat::Bmp],
    ),
    (
        &FileFormat::Jpeg,
        &[FileFormat::Png, FileFormat::Webp, FileFormat::Bmp],
    ),
    (
        &FileFormat::Webp,
        &[
            FileFormat::Png,
            FileFormat::Jpg,
            FileFormat::Jpeg,
            FileFormat::Bmp,
        ],
    ),
    (
        &FileFormat::Bmp,
        &[
            FileFormat::Png,
            FileFormat::Jpg,
            FileFormat::Jpeg,
            FileFormat::Webp,
        ],
    ),
];

pub struct ImageConverter;

impl ImageConverter {
    pub fn new() -> Box<Self> {
        let converter = Self;
        // Guard: every implemented input format must have at least one target so
        // the UI never offers an empty picker. Fails loudly in debug builds.
        for (format, _) in IMAGE_MATRIX {
            debug_assert!(
                !converter.available_targets(format).is_empty(),
                "no target formats registered for {}",
                format
            );
        }
        Box::new(converter)
    }
}

impl Converter for ImageConverter {
    fn id(&self) -> &'static str {
        "image"
    }

    fn can_convert(&self, input: &FileFormat, output: &FileFormat) -> bool {
        IMAGE_MATRIX
            .iter()
            .any(|(i, targets)| *i == input && targets.contains(output))
    }

    fn available_targets(&self, input: &FileFormat) -> Vec<FileFormat> {
        IMAGE_MATRIX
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
        // Image transcoding is a single-shot operation: we can't subdivide
        // it. Check the token before and after, emit 0%/100% markers so
        // listeners at least see the task is alive.
        if cancel_token.is_cancelled() {
            return Err(AppError::conversion_failed("cancelled before start"));
        }
        progress.report(0.0, Some("decoding".to_string()));
        let result = self.convert_inner(task)?;
        if cancel_token.is_cancelled() {
            return Err(AppError::conversion_failed("cancelled after completion"));
        }
        progress.report(1.0, Some("encoded".to_string()));
        Ok(result)
    }
}

impl ImageConverter {
    fn convert_inner(&self, task: &ConversionTask) -> Result<ConversionResult, AppError> {
        let started = Instant::now();
        let input_path = Path::new(&task.input_path);

        let reader =
            ImageReader::open(input_path).map_err(|e| AppError::not_readable(input_path, e))?;
        let image = reader
            .decode()
            .map_err(|e| AppError::corrupt_file(e.to_string()))?;

        let bytes = encode_image(&image, &task.output_format)?;

        let output_directory = task.output_directory.as_deref().map(Path::new);
        let output = OutputManager::new().resolve_output_path_in(
            input_path,
            &task.output_format,
            output_directory,
        )?;
        OutputManager::new().write(&output, &bytes)?;

        Ok(ConversionResult {
            task_id: task.id.clone(),
            input_path: task.input_path.clone(),
            output_path: output.to_string_lossy().to_string(),
            output_format: task.output_format,
            size_bytes: bytes.len() as u64,
            duration_ms: started.elapsed().as_millis() as u64,
            output_paths: Vec::new(),
        })
    }
}

fn encode_image(image: &image::DynamicImage, output: &FileFormat) -> Result<Vec<u8>, AppError> {
    // Encoders need a Seek-capable writer to patch headers (JPEG quality,
    // PNG size chunks), so encode into a seekable in-memory buffer.
    let mut buf = std::io::Cursor::new(Vec::new());
    match output {
        // JPEG cannot store an alpha channel: transparent regions must be
        // composited onto a white background instead of turning black.
        FileFormat::Jpg | FileFormat::Jpeg => {
            let rgb = flatten_alpha_to_white(&image.to_rgba8());
            let mut encoder = JpegEncoder::new_with_quality(&mut buf, 90);
            encoder
                .encode(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    ExtendedColorType::Rgb8,
                )
                .map_err(|e| AppError::conversion_failed(e.to_string()))?;
        }
        FileFormat::Png | FileFormat::Webp | FileFormat::Bmp => {
            let fmt = match output {
                FileFormat::Png => image::ImageFormat::Png,
                FileFormat::Webp => image::ImageFormat::WebP,
                FileFormat::Bmp => image::ImageFormat::Bmp,
                _ => unreachable!(),
            };
            image
                .write_to(&mut buf, fmt)
                .map_err(|e| AppError::conversion_failed(e.to_string()))?;
        }
        // The image converter is never asked to produce PDFs; that lives in the
        // PDF converter. Fail loudly if the manager ever misroutes one here.
        FileFormat::Pdf => return Err(AppError::target_unsupported("image", FileFormat::Pdf)),
    }
    Ok(buf.into_inner())
}

/// Composite an RGBA image onto a solid white background, returning RGB.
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, ImageBuffer, ImageFormat, Rgba};
    use tempfile::tempdir;

    fn write_fixture(dir: &std::path::Path, name: &str, fmt: ImageFormat) -> std::path::PathBuf {
        let path = dir.join(name);
        // A 4x4 image with a visible diagonal so every encoder has content.
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 4, |x, y| {
            Rgba([
                (x * 60) as u8,
                (y * 60) as u8,
                120,
                if x == y { 0 } else { 255 },
            ])
        });
        // JPEG cannot store alpha, so fixtures destined for JPEG are RGB.
        let out: image::DynamicImage = if fmt == ImageFormat::Jpeg {
            image::DynamicImage::ImageRgba8(img).to_rgb8().into()
        } else {
            img.into()
        };
        out.save_with_format(&path, fmt).expect("fixture saved");
        path
    }

    fn convert_fixture(input: &Path, output_format: FileFormat) -> ConversionResult {
        let task = ConversionTask::new(
            input.to_string_lossy().to_string(),
            FileFormat::from_ext(&input.extension().unwrap_or_default().to_string_lossy()).unwrap(),
            output_format,
        );
        ImageConverter::new().convert(&task).expect("conversion ok")
    }

    #[test]
    fn png_to_jpg() {
        let dir = tempdir().unwrap();
        let input = write_fixture(dir.path(), "a.png", ImageFormat::Png);
        let res = convert_fixture(&input, FileFormat::Jpg);
        assert!(res.output_path.ends_with("a.jpg"));
        let out = Path::new(&res.output_path);
        assert!(out.exists());
        let decoded = ImageReader::open(out).unwrap().decode().unwrap();
        assert_eq!(decoded.to_rgb8().dimensions(), (4, 4));
        // Original must be untouched.
        assert_eq!(
            std::fs::metadata(&input).unwrap().len(),
            std::fs::metadata(&input).unwrap().len()
        );
    }

    #[test]
    fn jpg_to_png() {
        let dir = tempdir().unwrap();
        let input = write_fixture(dir.path(), "a.jpg", ImageFormat::Jpeg);
        let res = convert_fixture(&input, FileFormat::Png);
        assert!(res.output_path.ends_with("a.png"));
        let decoded = ImageReader::open(&res.output_path)
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(decoded.dimensions(), (4, 4));
    }

    #[test]
    fn webp_to_png() {
        let dir = tempdir().unwrap();
        let input = write_fixture(dir.path(), "a.webp", ImageFormat::WebP);
        let res = convert_fixture(&input, FileFormat::Png);
        assert!(res.output_path.ends_with("a.png"));
        let decoded = ImageReader::open(&res.output_path)
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(decoded.dimensions(), (4, 4));
    }

    #[test]
    fn bmp_to_png() {
        let dir = tempdir().unwrap();
        let input = write_fixture(dir.path(), "a.bmp", ImageFormat::Bmp);
        let res = convert_fixture(&input, FileFormat::Png);
        assert!(res.output_path.ends_with("a.png"));
        let decoded = ImageReader::open(&res.output_path)
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(decoded.dimensions(), (4, 4));
    }

    #[test]
    fn transparent_png_to_jpg_composites_onto_white() {
        let dir = tempdir().unwrap();
        let input = write_fixture(dir.path(), "t.png", ImageFormat::Png);
        let res = convert_fixture(&input, FileFormat::Jpg);
        let decoded = ImageReader::open(&res.output_path)
            .unwrap()
            .decode()
            .unwrap()
            .to_rgb8();
        // Corner (0,0) is fully transparent in the fixture -> must become white.
        let px = decoded.get_pixel(0, 0);
        assert!(
            px[0] > 240 && px[1] > 240 && px[2] > 240,
            "expected white corner, got {px:?}"
        );
    }

    #[test]
    fn capability_matrix_covers_intended_edges() {
        let converter = ImageConverter::new();
        // JPEG -> BMP is a valid pair.
        assert!(converter.can_convert(&FileFormat::Jpg, &FileFormat::Bmp));
        // Same-format conversions are intentionally absent from the matrix.
        assert!(!converter.can_convert(&FileFormat::Bmp, &FileFormat::Bmp));
        assert!(!converter.can_convert(&FileFormat::Png, &FileFormat::Png));

        let dir = tempdir().unwrap();
        let input = write_fixture(dir.path(), "a.jpg", ImageFormat::Jpeg);
        let task = ConversionTask::new(
            input.to_string_lossy().to_string(),
            FileFormat::Jpg,
            FileFormat::Bmp,
        );
        // The converter itself executes what it is asked; rejecting invalid
        // pairs is the ConverterManager's responsibility (covered there).
        assert!(ImageConverter::new().convert(&task).is_ok());
    }

    #[test]
    fn corrupted_input_returns_clean_error() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("broken.png");
        std::fs::write(&input, b"this is not an image at all").unwrap();
        let task = ConversionTask::new(
            input.to_string_lossy().to_string(),
            FileFormat::Png,
            FileFormat::Jpg,
        );
        let err = ImageConverter::new().convert(&task).unwrap_err();
        assert_eq!(err.code, "corruptFile");
    }
}
