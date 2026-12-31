use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    /// Stable machine-readable code the frontend can localize.
    pub code: String,
    /// Human readable message (already localized-friendly).
    pub message: String,
}

impl AppError {
    fn new(code: &str, message: String, detail: Option<String>) -> Self {
        match &detail {
            Some(d) => log::error!("[{}] {} :: {}", code, message, d),
            None => log::error!("[{}] {}", code, message),
        }
        Self {
            code: code.to_string(),
            message,
        }
    }

    pub fn file_not_found(path: &std::path::Path) -> Self {
        Self::new(
            "fileNotFound",
            format!("File not found: {}", path.display()),
            Some(path.display().to_string()),
        )
    }

    pub fn not_readable(path: &std::path::Path, detail: impl fmt::Display) -> Self {
        Self::new(
            "notReadable",
            format!("Could not read file: {}", path.display()),
            Some(detail.to_string()),
        )
    }

    pub fn unsupported_format(detail: impl fmt::Display) -> Self {
        Self::new(
            "unsupportedFormat",
            "This file type is not supported yet.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn corrupt_file(detail: impl fmt::Display) -> Self {
        Self::new(
            "corruptFile",
            "The file appears to be corrupted or unreadable.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn target_unsupported(input: impl fmt::Display, output: impl fmt::Display) -> Self {
        Self::new(
            "targetUnsupported",
            format!("Conversion from {} to {} is not supported.", input, output),
            None,
        )
    }

    pub fn output_dir_not_writable(path: &std::path::Path) -> Self {
        Self::new(
            "outputDirNotWritable",
            format!("The output folder is not writable: {}", path.display()),
            None,
        )
    }

    pub fn output_create_failed(path: &std::path::Path, detail: impl fmt::Display) -> Self {
        Self::new(
            "outputCreateFailed",
            format!("Could not create output file: {}", path.display()),
            Some(detail.to_string()),
        )
    }

    pub fn conversion_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "conversionFailed",
            "The conversion failed.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn io(detail: impl fmt::Display) -> Self {
        Self::new(
            "io",
            "A file system error occurred.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn internal(detail: impl fmt::Display) -> Self {
        Self::new(
            "internal",
            "An unexpected error occurred.".to_string(),
            Some(detail.to_string()),
        )
    }

    /// The file claims to be a PDF (or matches PDF magic bytes) but cannot be
    /// opened as one.
    pub fn invalid_pdf(detail: impl fmt::Display) -> Self {
        Self::new(
            "invalidPdf",
            "The PDF file could not be read.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_encrypted(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfEncrypted",
            "This PDF is password protected and isn't supported yet.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn invalid_page_range(detail: impl fmt::Display) -> Self {
        Self::new(
            "invalidPageRange",
            "The page range is not valid.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn page_out_of_range(detail: impl fmt::Display) -> Self {
        Self::new(
            "pageOutOfRange",
            "One or more pages are outside the document.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_render_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfRenderFailed",
            "The PDF pages could not be rendered.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_create_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfCreateFailed",
            "The PDF could not be created.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_merge_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfMergeFailed",
            "The PDFs could not be merged.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_split_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfSplitFailed",
            "The PDF could not be split.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_extract_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfExtractFailed",
            "The pages could not be extracted.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_rotate_failed(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfRotateFailed",
            "The pages could not be rotated.".to_string(),
            Some(detail.to_string()),
        )
    }

    pub fn pdf_write_failed(path: &std::path::Path, detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfWriteFailed",
            format!("Could not write the PDF file: {}", path.display()),
            Some(detail.to_string()),
        )
    }

    /// The bundled PDFium runtime (pdfium.dll / libpdfium.dylib) could not be
    /// located or loaded.
    /// This should not happen on a correctly bundled build; it is surfaced so
    /// the app degrades gracefully instead of crashing.
    pub fn pdf_runtime_missing(detail: impl fmt::Display) -> Self {
        Self::new(
            "pdfRuntimeMissing",
            "The PDF engine is not available in this build.".to_string(),
            Some(detail.to_string()),
        )
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::io(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_returns_friendly_message() {
        let err = AppError::target_unsupported("PNG", "EXE");
        assert_eq!(
            err.to_string(),
            "Conversion from PNG to EXE is not supported."
        );
        assert_eq!(err.code, "targetUnsupported");
    }
}
