use serde::{Deserialize, Serialize};
use std::fmt;

/// File formats Moushift understands natively.
///
/// This is deliberately a closed enum for the formats the engine can
/// actually work with. Formats that are merely *recognized* (Office,
/// audio, video, archives) but not yet implemented live only in
/// [`crate::files::detector::FileCategory`] until their converters land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    Png,
    Jpg,
    Jpeg,
    Webp,
    Bmp,
    Pdf,
}

impl FileFormat {
    /// All currently implemented formats.
    pub const ALL: [FileFormat; 6] = [
        FileFormat::Png,
        FileFormat::Jpg,
        FileFormat::Jpeg,
        FileFormat::Webp,
        FileFormat::Bmp,
        FileFormat::Pdf,
    ];

    /// Resolve a file extension (without the leading dot) to a format.
    pub fn from_ext(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(FileFormat::Png),
            "jpg" | "jpe" => Some(FileFormat::Jpg),
            "jpeg" => Some(FileFormat::Jpeg),
            "webp" => Some(FileFormat::Webp),
            "bmp" => Some(FileFormat::Bmp),
            "pdf" => Some(FileFormat::Pdf),
            _ => None,
        }
    }

    /// Canonical file extension used when writing output files.
    pub fn ext(&self) -> &'static str {
        match self {
            FileFormat::Png => "png",
            FileFormat::Jpg => "jpg",
            FileFormat::Jpeg => "jpeg",
            FileFormat::Webp => "webp",
            FileFormat::Bmp => "bmp",
            FileFormat::Pdf => "pdf",
        }
    }

    /// Uppercase display label (e.g. "WEBP").
    pub fn label(&self) -> &'static str {
        match self {
            FileFormat::Png => "PNG",
            FileFormat::Jpg => "JPG",
            FileFormat::Jpeg => "JPEG",
            FileFormat::Webp => "WEBP",
            FileFormat::Bmp => "BMP",
            FileFormat::Pdf => "PDF",
        }
    }
}

impl fmt::Display for FileFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_mapping_is_case_insensitive() {
        assert_eq!(FileFormat::from_ext("PNG"), Some(FileFormat::Png));
        assert_eq!(FileFormat::from_ext("Jpg"), Some(FileFormat::Jpg));
        assert_eq!(FileFormat::from_ext("jPeG"), Some(FileFormat::Jpeg));
        assert_eq!(FileFormat::from_ext("webp"), Some(FileFormat::Webp));
        assert_eq!(FileFormat::from_ext("BMP"), Some(FileFormat::Bmp));
        assert_eq!(FileFormat::from_ext("exe"), None);
    }

    #[test]
    fn labels_and_extensions_are_consistent() {
        for f in FileFormat::ALL {
            assert_eq!(FileFormat::from_ext(f.ext()), Some(f));
            assert!(!f.label().is_empty());
        }
    }
}
