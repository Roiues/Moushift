use super::merger::load_tool_doc;
use super::page_range::PageRange;
use super::renderer;
use super::splitter::select_pages;
use crate::errors::AppError;
use crate::files::output::OutputManager;
use std::path::Path;

/// Extract selected pages (in the user's specified order) into a new PDF:
///   report.pdf, "1,3,5-7"  ->  report - extracted.pdf
pub fn extract_pages(input: &Path, spec: &str) -> Result<std::path::PathBuf, AppError> {
    let page_count = renderer::page_count(input)?;
    let pages = PageRange::parse(spec, page_count)?;
    let mut doc = load_tool_doc(input)?;
    let mut selected = select_pages(&mut doc, &pages)?;

    let dir = input
        .parent()
        .ok_or_else(|| AppError::output_dir_not_writable(input))?;
    let stem = input
        .file_stem()
        .ok_or_else(|| AppError::pdf_extract_failed("file has no base name"))?
        .to_string_lossy()
        .to_string();

    let output = OutputManager::new();
    let path = output.resolve_unique(dir, &format!("{} - extracted.pdf", stem))?;
    selected
        .save(&path)
        .map_err(|e| AppError::pdf_write_failed(&path, e))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::test_helpers::write_pdf;
    use tempfile::tempdir;

    fn page_height(path: &std::path::Path, n: u32) -> i64 {
        let doc = lopdf::Document::load(path).unwrap();
        let pages = doc.get_pages();
        let pid = pages.get(&n).unwrap();
        doc.get_dictionary(*pid)
            .unwrap()
            .get(b"MediaBox")
            .unwrap()
            .as_array()
            .unwrap()[3]
            .as_i64()
            .unwrap()
    }

    #[test]
    fn extracts_selected_pages() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 5);
        let out = extract_pages(&pdf, "1,3").unwrap();
        assert_eq!(
            out.file_name().unwrap().to_string_lossy(),
            "report - extracted.pdf"
        );
        assert_eq!(lopdf::Document::load(&out).unwrap().get_pages().len(), 2);
    }

    #[test]
    fn extract_preserves_user_order() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 4);
        let out = extract_pages(&pdf, "3,1").unwrap();
        assert_eq!(lopdf::Document::load(&out).unwrap().get_pages().len(), 2);
        assert_eq!(page_height(&out, 1), 230);
        assert_eq!(page_height(&out, 2), 210);
    }

    #[test]
    fn extract_rejects_invalid_range() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        assert_eq!(
            extract_pages(&pdf, "abc").unwrap_err().code,
            "invalidPageRange"
        );
        assert_eq!(
            extract_pages(&pdf, "8").unwrap_err().code,
            "pageOutOfRange"
        );
    }
}
