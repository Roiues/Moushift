use super::formats::FileFormat;
use serde::{Deserialize, Serialize};

/// The outcome of a finished conversion, returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionResult {
    pub task_id: String,
    pub input_path: String,
    pub output_path: String,
    pub output_format: FileFormat,
    pub size_bytes: u64,
    pub duration_ms: u64,
}
