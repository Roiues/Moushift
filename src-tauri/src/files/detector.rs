use super::super::conversion::formats::FileFormat;
use crate::errors::AppError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::Path;

/// High-level category used by the UI for messaging and future routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileCategory {
    Image,
    Pdf,
    Office,
    Audio,
    Video,
    Archive,
    Unknown,
}

/// What the frontend learns about a chosen file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedFile {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    /// `Some` only for formats the conversion engine implements (V0.1: images).
    pub format: Option<FileFormat>,
    pub category: FileCategory,
    /// True when this file can actually be converted in this version.
    pub is_supported: bool,
}

/// Identifies files by combining content signatures (magic bytes) with the
/// file extension. The detector is designed so richer sniffing (PDF `%PDF`,
/// Office ZIP magic, media containers...) can be layered in later without
/// changing how the UI consumes its output.
pub struct FileDetector;

impl Default for FileDetector {
    fn default() -> Self {
        Self
    }
}

impl FileDetector {
    pub fn new() -> Self {
        Self
    }

    pub fn detect(&self, path_str: &str) -> Result<DetectedFile, AppError> {
        let path = Path::new(path_str);
        if !path.exists() {
            return Err(AppError::file_not_found(path));
        }

        let metadata = fs::metadata(path).map_err(|e| AppError::not_readable(path, e))?;
        if !metadata.is_file() {
            return Err(AppError::not_readable(path, "Path is not a regular file"));
        }

        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let extension = path
            .extension()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        let (format, category, is_supported) = self.classify(path, &extension);

        let detected = DetectedFile {
            path: path_str.to_string(),
            name: name.clone(),
            extension: extension.clone(),
            size: metadata.len(),
            format,
            category,
            is_supported,
        };

        log::info!(
            "file detected: name={} category={:?} format={:?} size={}",
            name,
            category,
            format,
            metadata.len()
        );
        Ok(detected)
    }

    fn classify(
        &self,
        path: &Path,
        extension: &str,
    ) -> (Option<FileFormat>, FileCategory, bool) {
        // Content signatures are authoritative when they match.
        if let Some(codec) = self.sniff_image_codec(path) {
            let format = match codec {
                ImageCodec::Png => FileFormat::Png,
                ImageCodec::Webp => FileFormat::Webp,
                ImageCodec::Bmp => FileFormat::Bmp,
                // JPEG content cannot distinguish .jpg from .jpeg; the
                // extension decides the user-facing label.
                ImageCodec::Jpeg => match extension {
                    "jpeg" => FileFormat::Jpeg,
                    _ => FileFormat::Jpg,
                },
            };
            return (Some(format), FileCategory::Image, true);
        }

        // Fall back to the extension for known formats.
        if let Some(format) = FileFormat::from_ext(extension) {
            return (Some(format), FileCategory::Image, true);
        }

        let category = category_for_extension(extension);
        (None, category, false)
    }

    fn sniff_image_codec(&self, path: &Path) -> Option<ImageCodec> {
        let mut file = fs::File::open(path).ok()?;
        let mut header = [0u8; 16];
        let n = file.read(&mut header).ok()?;
        let h = &header[..n];

        if n >= 8 && h[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
            return Some(ImageCodec::Png);
        }
        if n >= 3 && h[0..3] == [0xFF, 0xD8, 0xFF] {
            return Some(ImageCodec::Jpeg);
        }
        if n >= 12 && &h[0..4] == b"RIFF" && &h[8..12] == b"WEBP" {
            return Some(ImageCodec::Webp);
        }
        if n >= 2 && h[0..2] == [0x42, 0x4D] {
            return Some(ImageCodec::Bmp);
        }
        None
    }
}

enum ImageCodec {
    Png,
    Jpeg,
    Webp,
    Bmp,
}

/// Recognized-but-not-yet-implemented formats get a category so the UI can
/// say "coming soon" instead of crashing.
fn category_for_extension(ext: &str) -> FileCategory {
    match ext {
        "pdf" => FileCategory::Pdf,
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "rtf"
        | "txt" | "md" | "csv" | "epub" => FileCategory::Office,
        "mp3" | "wav" | "ogg" | "flac" | "aac" | "m4a" | "wma" | "opus" | "mid" | "midi" => {
            FileCategory::Audio
        }
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg"
        | "ts" | "3gp" => FileCategory::Video,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" | "iso" | "cab" => {
            FileCategory::Archive
        }
        "gif" | "tiff" | "tif" | "avif" | "svg" | "ico" | "heic" | "heif" | "jfif" | "jpe" => {
            FileCategory::Image
        }
        _ => FileCategory::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Rgba};
    use std::path::PathBuf;
    use tempfile::tempdir;

    fn write_image(dir: &Path, name: &str, fmt: ImageFormat) -> PathBuf {
        let path = dir.join(name);
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(2, 2, |x, y| {
            Rgba([(x * 80) as u8, (y * 80) as u8, 120, 255])
        });
        let out: image::DynamicImage = if fmt == ImageFormat::Jpeg {
            image::DynamicImage::ImageRgba8(img).to_rgb8().into()
        } else {
            img.into()
        };
        out.save_with_format(&path, fmt).unwrap();
        path
    }

    #[test]
    fn detects_png_by_content_and_extension() {
        let dir = tempdir().unwrap();
        let path = write_image(dir.path(), "a.png", ImageFormat::Png);
        let d = FileDetector::new().detect(&path.to_string_lossy()).unwrap();
        assert_eq!(d.format, Some(FileFormat::Png));
        assert_eq!(d.category, FileCategory::Image);
        assert!(d.is_supported);
        assert_eq!(d.size, std::fs::metadata(&path).unwrap().len());
    }

    #[test]
    fn detects_jpg_and_jpeg() {
        let dir = tempdir().unwrap();
        let jpg = write_image(dir.path(), "a.jpg", ImageFormat::Jpeg);
        let d = FileDetector::new().detect(&jpg.to_string_lossy()).unwrap();
        assert_eq!(d.format, Some(FileFormat::Jpg));

        let jpeg = write_image(dir.path(), "b.jpeg", ImageFormat::Jpeg);
        let d = FileDetector::new().detect(&jpeg.to_string_lossy()).unwrap();
        assert_eq!(d.format, Some(FileFormat::Jpeg));
    }

    #[test]
    fn detects_webp_and_bmp() {
        let dir = tempdir().unwrap();
        let webp = write_image(dir.path(), "a.webp", ImageFormat::WebP);
        let d = FileDetector::new().detect(&webp.to_string_lossy()).unwrap();
        assert_eq!(d.format, Some(FileFormat::Webp));

        let bmp = write_image(dir.path(), "a.bmp", ImageFormat::Bmp);
        let d = FileDetector::new().detect(&bmp.to_string_lossy()).unwrap();
        assert_eq!(d.format, Some(FileFormat::Bmp));
    }

    #[test]
    fn content_wins_over_misleading_extension() {
        let dir = tempdir().unwrap();
        // A real PNG mislabeled as .txt must still be detected as PNG.
        let png = write_image(dir.path(), "sneaky.txt", ImageFormat::Png);
        let d = FileDetector::new().detect(&png.to_string_lossy()).unwrap();
        assert_eq!(d.format, Some(FileFormat::Png));
        assert!(d.is_supported);
    }

    #[test]
    fn known_future_formats_are_marked_unsupported_but_categorized() {
        let dir = tempdir().unwrap();
        let pdf = dir.path().join("doc.pdf");
        std::fs::write(&pdf, b"%PDF-1.4 fake").unwrap();
        let d = FileDetector::new().detect(&pdf.to_string_lossy()).unwrap();
        assert_eq!(d.format, None);
        assert_eq!(d.category, FileCategory::Pdf);
        assert!(!d.is_supported);
    }

    #[test]
    fn unknown_extension_is_unsupported() {
        let dir = tempdir().unwrap();
        let f = dir.path().join("mystery.xyz");
        std::fs::write(&f, b"whatever").unwrap();
        let d = FileDetector::new().detect(&f.to_string_lossy()).unwrap();
        assert_eq!(d.format, None);
        assert_eq!(d.category, FileCategory::Unknown);
        assert!(!d.is_supported);
    }

    #[test]
    fn missing_file_returns_clean_error() {
        let err = FileDetector::new()
            .detect("C:/definitely/does/not/exist.png")
            .unwrap_err();
        assert_eq!(err.code, "fileNotFound");
    }
}
