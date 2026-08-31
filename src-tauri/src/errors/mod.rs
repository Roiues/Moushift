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
        assert_eq!(err.to_string(), "Conversion from PNG to EXE is not supported.");
        assert_eq!(err.code, "targetUnsupported");
    }
}
