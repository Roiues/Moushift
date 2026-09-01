pub mod creator;
pub mod extractor;
pub mod merger;
pub mod page_range;
pub mod renderer;
pub mod rotator;
pub mod runtime;
pub mod splitter;

use crate::errors::AppError;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Output quality for PDF page rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PdfQuality {
    /// ~150 DPI, the default.
    Standard,
    /// ~300 DPI.
    High,
}

impl Default for PdfQuality {
    fn default() -> Self {
        Self::Standard
    }
}

impl PdfQuality {
    pub fn dpi(&self) -> f32 {
        match self {
            PdfQuality::Standard => 150.0,
            PdfQuality::High => 300.0,
        }
    }

    /// Scale factor applied to the 72-dpi PDF coordinate space.
    pub fn scale_factor(&self) -> f32 {
        self.dpi() / 72.0
    }
}

/// Map a Pdfium load failure onto Moushift's stable error codes.
pub(crate) fn map_load_error(path: &Path, err: PdfiumError) -> AppError {
    match &err {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)
        | PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::SecurityError) => {
            AppError::pdf_encrypted(err.to_string())
        }
        PdfiumError::IoError(_) => AppError::not_readable(path, err),
        _ => AppError::invalid_pdf(err.to_string()),
    }
}

/// Open a PDF through the bundled Pdfium runtime (password = none).
pub(crate) fn open_document(path: &Path) -> Result<PdfDocument<'static>, AppError> {
    let pdfium = runtime::pdfium()?;
    pdfium
        .load_pdf_from_file(path, None)
        .map_err(|e| map_load_error(path, e))
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use std::path::PathBuf;

    /// Build a minimal but structurally valid `pages`-page PDF.
    pub(crate) fn write_pdf(dir: &std::path::Path, name: &str, pages: u32) -> PathBuf {
        let mut body = String::from("%PDF-1.4\n");
        let mut offsets: Vec<usize> = vec![0]; // index = object number
        let mut next = |body: &mut String, text: String, offsets: &mut Vec<usize>| -> usize {
            let num = offsets.len();
            offsets.push(body.len());
            body.push_str(&format!("{} 0 obj\n{}endobj\n", num, text));
            num
        };

        for page in 1..=pages {
            let parent = pages + 1;
            next(
                &mut body,
                format!(
                    "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 300 {}] >>",
                    parent,
                    200 + page * 10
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
}
