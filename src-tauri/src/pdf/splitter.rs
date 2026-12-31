use super::merger::{finalize, load_tool_doc};
use super::page_range::PageRange;
use super::renderer;
use crate::errors::AppError;
use crate::files::output::OutputManager;
use lopdf::{Document, Object, ObjectId};
use std::path::{Path, PathBuf};

/// Split a PDF so every page becomes its own single-page PDF:
///   report.pdf  ->  report - 1.pdf, report - 2.pdf, report - 3.pdf
pub fn split_every_page(input: &Path) -> Result<Vec<PathBuf>, AppError> {
    let page_count = renderer::page_count(input)?;

    let dir = input
        .parent()
        .ok_or_else(|| AppError::output_dir_not_writable(input))?;
    let stem = input
        .file_stem()
        .ok_or_else(|| AppError::pdf_split_failed("file has no base name"))?
        .to_string_lossy()
        .to_string();

    let output = OutputManager::new();
    let mut paths = Vec::with_capacity(page_count as usize);
    for page_no in 1..=page_count {
        // `select_pages` consumes the document it is given, so each single-page
        // output starts from a fresh load of the source.
        let mut doc = load_tool_doc(input)?;
        let mut single = select_pages(&mut doc, &[page_no])?;
        let name = format!("{} - {}.pdf", stem, page_no);
        let path = output.resolve_unique(dir, &name)?;
        single
            .save(&path)
            .map_err(|e| AppError::pdf_write_failed(&path, e))?;
        paths.push(path);
    }
    Ok(paths)
}

/// Split a PDF into a single file containing the given page range:
///   report.pdf  ->  report - pages 1-3.pdf
pub fn split_range(input: &Path, spec: &str) -> Result<PathBuf, AppError> {
    let page_count = renderer::page_count(input)?;
    let pages = PageRange::parse(spec, page_count)?;
    let mut doc = load_tool_doc(input)?;
    let mut selected = select_pages(&mut doc, &pages)?;

    let dir = input
        .parent()
        .ok_or_else(|| AppError::output_dir_not_writable(input))?;
    let stem = input
        .file_stem()
        .ok_or_else(|| AppError::pdf_split_failed("file has no base name"))?
        .to_string_lossy()
        .to_string();
    let label: String = spec.trim().chars().filter(|c| !c.is_whitespace()).collect();

    let output = OutputManager::new();
    let path = output.resolve_unique(dir, &format!("{} - pages {}.pdf", stem, label))?;
    selected
        .save(&path)
        .map_err(|e| AppError::pdf_write_failed(&path, e))?;
    Ok(path)
}

/// Build a new document containing only `indices` (1-based, in the given
/// order) copied from `src`. The source document is consumed.
pub(super) fn select_pages(src: &mut Document, indices: &[u32]) -> Result<Document, AppError> {
    if indices.is_empty() {
        return Err(AppError::pdf_split_failed("no pages selected"));
    }
    src.renumber_objects_with(1);
    let page_ids: std::collections::BTreeMap<u32, ObjectId> = src.get_pages();
    let mut selected: Vec<ObjectId> = Vec::with_capacity(indices.len());
    for &n in indices {
        let pid = page_ids
            .get(&n)
            .copied()
            .ok_or_else(|| AppError::page_out_of_range(format!("page {} does not exist", n)))?;
        selected.push(pid);
    }

    let mut out = Document::with_version("1.7");
    out.objects = std::mem::take(&mut src.objects);
    out.max_id = src.max_id;

    let pages_id = out.new_object_id();
    let mut kids: Vec<Object> = Vec::with_capacity(selected.len());
    for pid in &selected {
        if let Ok(dict) = out.get_object_mut(*pid).and_then(|o| o.as_dict_mut()) {
            dict.set("Parent", pages_id);
        }
        kids.push(Object::Reference(*pid));
    }

    finalize(&mut out, pages_id, kids)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::renderer;
    use crate::pdf::test_helpers::write_pdf;
    use tempfile::tempdir;

    fn page_count(path: &std::path::Path) -> usize {
        lopdf::Document::load(path).unwrap().get_pages().len()
    }

    #[test]
    fn split_every_page_creates_one_pdf_per_page() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        let out = split_every_page(&pdf).unwrap();
        assert_eq!(out.len(), 3);
        for (i, p) in out.iter().enumerate() {
            assert_eq!(page_count(p), 1);
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            assert_eq!(name, format!("report - {}.pdf", i + 1));
        }
    }

    #[test]
    fn split_range_creates_single_file_with_range_pages() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 5);
        let out = split_range(&pdf, "2-4").unwrap();
        assert_eq!(
            out.file_name().unwrap().to_string_lossy(),
            "report - pages 2-4.pdf"
        );
        assert_eq!(page_count(&out), 3);
    }

    #[test]
    fn split_range_rejects_out_of_bounds() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        let err = split_range(&pdf, "6").unwrap_err();
        assert_eq!(err.code, "pageOutOfRange");
    }

    #[test]
    fn split_range_preserves_user_order() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 4);
        let out = split_range(&pdf, "3,1").unwrap();
        assert_eq!(page_count(&out), 2);
        let doc = lopdf::Document::load(&out).unwrap();
        let pages = doc.get_pages();
        let height = |n: u32| -> i64 {
            let pid = pages.get(&n).unwrap();
            doc.get_dictionary(*pid)
                .unwrap()
                .get(b"MediaBox")
                .unwrap()
                .as_array()
                .unwrap()[3]
                .as_i64()
                .unwrap()
        };
        // Page 1 of the output must be original page 3 (height 230), page 2
        // must be original page 1 (height 210).
        assert_eq!(height(1), 230);
        assert_eq!(height(2), 210);
    }

    #[test]
    fn split_every_page_round_trips_through_pdfium() {
        let dir = tempdir().unwrap();
        let probe = write_pdf(dir.path(), "probe.pdf", 1);
        if renderer::page_count(&probe).is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        for p in split_every_page(&pdf).unwrap() {
            assert_eq!(renderer::page_count(&p).unwrap(), 1);
        }
    }
}
