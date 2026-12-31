use super::renderer;
use crate::errors::AppError;
use lopdf::{dictionary, Document, Object};
use std::path::Path;

/// Concatenate PDFs into a single document.
///
/// Pages are appended strictly in the order the input paths are given — the
/// caller (UI) owns the ordering; files are never re-sorted here.
pub fn merge_pdfs(inputs: &[std::path::PathBuf], output: &Path) -> Result<(), AppError> {
    if inputs.len() < 2 {
        return Err(AppError::pdf_merge_failed(
            "need at least two PDFs to merge",
        ));
    }

    let mut out = Document::with_version("1.7");
    let pages_id = out.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let mut max_id = out.max_id;

    for path in inputs {
        renderer::check_openable(path)?;
        let mut doc = load_tool_doc(path)?;
        if doc.is_encrypted() {
            return Err(AppError::pdf_encrypted(path.display().to_string()));
        }
        doc.renumber_objects_with(max_id + 1);
        let page_ids: Vec<lopdf::ObjectId> = doc.page_iter().collect();
        for (id, object) in std::mem::take(&mut doc.objects) {
            out.objects.insert(id, object);
        }
        max_id = max_id.max(doc.max_id);
        for pid in page_ids {
            if let Ok(dict) = out.get_object_mut(pid).and_then(|o| o.as_dict_mut()) {
                dict.set("Parent", pages_id);
            }
            kids.push(Object::Reference(pid));
        }
    }

    out.max_id = max_id;
    finalize(&mut out, pages_id, kids)?;
    out.save(output)
        .map_err(|e| AppError::pdf_write_failed(output, e))?;
    Ok(())
}

/// Rebuild the page tree root + catalog for a document assembled from other
/// documents' objects, so nothing references the source page trees.
pub(super) fn finalize(
    doc: &mut Document,
    pages_id: lopdf::ObjectId,
    kids: Vec<Object>,
) -> Result<(), AppError> {
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count,
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set(
        "Producer",
        Object::string_literal(format!("Moushift {}", env!("CARGO_PKG_VERSION"))),
    );
    doc.compress();
    Ok(())
}

pub(super) fn load_tool_doc(path: &Path) -> Result<Document, AppError> {
    Document::load(path).map_err(|e| AppError::invalid_pdf(format!("{}: {}", path.display(), e)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::renderer;
    use crate::pdf::test_helpers::write_pdf;
    use tempfile::tempdir;

    #[test]
    fn merge_two_pdfs_adds_pages() {
        let dir = tempdir().unwrap();
        let a = write_pdf(dir.path(), "a.pdf", 2);
        let b = write_pdf(dir.path(), "b.pdf", 3);
        let out = dir.path().join("merged.pdf");
        merge_pdfs(&[a, b], &out).unwrap();
        let doc = lopdf::Document::load(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 5);
    }

    #[test]
    fn merge_requires_at_least_two_inputs() {
        let dir = tempdir().unwrap();
        let a = write_pdf(dir.path(), "a.pdf", 1);
        let out = dir.path().join("merged.pdf");
        let err = merge_pdfs(&[a], &out).unwrap_err();
        assert_eq!(err.code, "pdfMergeFailed");
    }

    #[test]
    fn merged_document_round_trips_through_pdfium() {
        let dir = tempdir().unwrap();
        let probe = write_pdf(dir.path(), "probe.pdf", 1);
        if renderer::page_count(&probe).is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let a = write_pdf(dir.path(), "a.pdf", 1);
        let b = write_pdf(dir.path(), "b.pdf", 2);
        let out = dir.path().join("merged.pdf");
        merge_pdfs(&[a, b], &out).unwrap();
        assert_eq!(renderer::page_count(&out).unwrap(), 3);
    }
}
