use super::merger::load_tool_doc;
use super::page_range::PageRange;
use super::renderer;
use crate::errors::AppError;
use std::path::Path;

/// Rotate selected pages by a multiple of 90° and write a NEW PDF — the source
/// is never modified. Rotation only changes each page's `/Rotate` entry, so
/// text, vector art, fonts and searchability are preserved.
pub fn rotate_pages(
    input: &Path,
    output: &Path,
    angle: i64,
    target_spec: Option<&str>,
) -> Result<(), AppError> {
    let normalized_angle = ((angle % 360) + 360) % 360;
    if normalized_angle % 90 != 0 {
        return Err(AppError::pdf_rotate_failed(
            "angle must be a multiple of 90",
        ));
    }
    if normalized_angle == 0 {
        return Err(AppError::pdf_rotate_failed("rotation angle is 0"));
    }

    let page_count = renderer::page_count(input)?;
    let targets: Option<Vec<u32>> = match target_spec {
        Some(spec) if !spec.trim().is_empty() => Some(PageRange::parse(spec, page_count)?),
        _ => None, // rotate every page
    };

    let mut doc = load_tool_doc(input)?;
    if doc.is_encrypted() {
        return Err(AppError::pdf_encrypted(input.display().to_string()));
    }

    let pages = doc.get_pages();
    for (page_no, pid) in pages {
        if let Some(targets) = &targets {
            if !targets.contains(&page_no) {
                continue;
            }
        }
        let dict = doc
            .get_object_mut(pid)
            .and_then(|o| o.as_dict_mut())
            .map_err(|e| AppError::pdf_rotate_failed(e.to_string()))?;
        let current = dict.get(b"Rotate").and_then(|o| o.as_i64()).unwrap_or(0);
        dict.set("Rotate", (current + normalized_angle) % 360);
    }

    doc.compress();
    doc.save(output)
        .map_err(|e| AppError::pdf_write_failed(output, e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::renderer;
    use crate::pdf::test_helpers::write_pdf;
    use tempfile::tempdir;

    fn rotation(path: &std::path::Path, n: u32) -> i64 {
        let doc = lopdf::Document::load(path).unwrap();
        let pages = doc.get_pages();
        let pid = pages.get(&n).unwrap();
        doc.get_dictionary(*pid)
            .unwrap()
            .get(b"Rotate")
            .and_then(|o| o.as_i64())
            .unwrap_or(0)
    }

    #[test]
    fn rotates_only_the_targeted_page() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 3);
        let out = dir.path().join("report - rotated.pdf");
        rotate_pages(&pdf, &out, 90, Some("2")).unwrap();

        assert_eq!(renderer::page_count(&out).unwrap(), 3);
        assert_eq!(rotation(&out, 1), 0);
        assert_eq!(rotation(&out, 2), 90);
        assert_eq!(rotation(&out, 3), 0);
    }

    #[test]
    fn rotates_all_pages_when_no_target_given() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 2);
        let out = dir.path().join("report - rotated.pdf");
        rotate_pages(&pdf, &out, 270, None).unwrap();
        assert_eq!(rotation(&out, 1), 270);
        assert_eq!(rotation(&out, 2), 270);
    }

    #[test]
    fn source_file_is_never_modified() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 2);
        let before = std::fs::read(&pdf).unwrap();
        let out = dir.path().join("report - rotated.pdf");
        rotate_pages(&pdf, &out, 90, None).unwrap();
        assert_eq!(std::fs::read(&pdf).unwrap(), before);
        assert_ne!(std::fs::read(&out).unwrap(), before);
    }

    #[test]
    fn rejects_non_multiple_of_90() {
        let dir = tempdir().unwrap();
        let pdf = write_pdf(dir.path(), "report.pdf", 1);
        let out = dir.path().join("report - rotated.pdf");
        assert_eq!(
            rotate_pages(&pdf, &out, 45, None).unwrap_err().code,
            "pdfRotateFailed"
        );
    }
}
