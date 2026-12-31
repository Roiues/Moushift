use crate::errors::AppError;

/// Parses page-range specs into the concrete list of 1-based page numbers.
///
/// Accepted forms (whitespace tolerant, comma separated, ranges ascending):
///   "1", "1-3", "1,3,5", "1-3,5,8-10", "3,1,2"
///
/// The user-specified order is preserved: "3,1,2" yields pages [3, 1, 2].
///
/// Everything is validated here on the Rust side. The UI only ever forwards
/// the raw string.
pub struct PageRange;

impl PageRange {
    pub fn parse(spec: &str, page_count: u32) -> Result<Vec<u32>, AppError> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err(AppError::invalid_page_range("empty page range"));
        }
        if page_count == 0 {
            return Err(AppError::invalid_pdf("document has no pages"));
        }

        let mut pages: Vec<u32> = Vec::new();
        for token in trimmed.split(',') {
            let token = token.trim();
            if token.is_empty() {
                return Err(AppError::invalid_page_range(format!(
                    "empty segment in '{}'",
                    spec
                )));
            }
            match token.split_once('-') {
                Some((start, end)) => {
                    if start.trim().is_empty() || end.trim().is_empty() {
                        return Err(AppError::invalid_page_range(format!(
                            "malformed range '{}'",
                            token
                        )));
                    }
                    let start = parse_positive(token, start)?;
                    let end = parse_positive(token, end)?;
                    if end < start {
                        return Err(AppError::invalid_page_range(format!(
                            "range '{}' is not ascending",
                            token
                        )));
                    }
                    if start > page_count || end > page_count {
                        return Err(AppError::page_out_of_range(format!(
                            "range '{}' exceeds the {} pages in the document",
                            token, page_count
                        )));
                    }
                    pages.extend(start..=end);
                }
                None => {
                    let page = parse_positive(token, token)?;
                    if page > page_count {
                        return Err(AppError::page_out_of_range(format!(
                            "page {} exceeds the {} pages in the document",
                            page, page_count
                        )));
                    }
                    pages.push(page);
                }
            }
        }
        Ok(pages)
    }
}

fn parse_positive(segment: &str, input: &str) -> Result<u32, AppError> {
    let value: u32 = input
        .trim()
        .parse()
        .map_err(|_| AppError::invalid_page_range(format!("'{}' is not a page number", segment)))?;
    if value == 0 {
        return Err(AppError::invalid_page_range(
            "page numbers start at 1".to_string(),
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_page() {
        assert_eq!(PageRange::parse("1", 5).unwrap(), vec![1]);
        assert_eq!(PageRange::parse("5", 5).unwrap(), vec![5]);
        assert_eq!(PageRange::parse(" 3 ", 5).unwrap(), vec![3]);
    }

    #[test]
    fn simple_range() {
        assert_eq!(PageRange::parse("1-3", 5).unwrap(), vec![1, 2, 3]);
    }

    #[test]
    fn comma_separated() {
        assert_eq!(PageRange::parse("1,3,5", 5).unwrap(), vec![1, 3, 5]);
    }

    #[test]
    fn mixed_ranges() {
        assert_eq!(
            PageRange::parse("1-3,5,8-10", 12).unwrap(),
            vec![1, 2, 3, 5, 8, 9, 10]
        );
    }

    #[test]
    fn preserves_user_order() {
        assert_eq!(PageRange::parse("3,1,2", 5).unwrap(), vec![3, 1, 2]);
        assert_eq!(PageRange::parse("5,1-2,4", 5).unwrap(), vec![5, 1, 2, 4]);
    }

    #[test]
    fn whitespace_tolerant() {
        assert_eq!(
            PageRange::parse(" 1 , 3 - 5 , 7 ", 10).unwrap(),
            vec![1, 3, 4, 5, 7]
        );
    }

    #[test]
    fn rejects_zero() {
        assert_eq!(
            PageRange::parse("0", 5).unwrap_err().code,
            "invalidPageRange"
        );
        assert_eq!(
            PageRange::parse("0-2", 5).unwrap_err().code,
            "invalidPageRange"
        );
    }

    #[test]
    fn rejects_negative() {
        assert_eq!(
            PageRange::parse("-1", 5).unwrap_err().code,
            "invalidPageRange"
        );
        assert_eq!(
            PageRange::parse("1--2", 5).unwrap_err().code,
            "invalidPageRange"
        );
    }

    #[test]
    fn rejects_descending_range() {
        let err = PageRange::parse("3-1", 5).unwrap_err();
        assert_eq!(err.code, "invalidPageRange");
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(
            PageRange::parse("abc", 5).unwrap_err().code,
            "invalidPageRange"
        );
        assert_eq!(
            PageRange::parse("1,x", 5).unwrap_err().code,
            "invalidPageRange"
        );
    }

    #[test]
    fn rejects_open_ranges() {
        assert_eq!(
            PageRange::parse("1-", 5).unwrap_err().code,
            "invalidPageRange"
        );
        assert_eq!(
            PageRange::parse("-3", 5).unwrap_err().code,
            "invalidPageRange"
        );
    }

    #[test]
    fn rejects_out_of_range() {
        let err = PageRange::parse("999", 5).unwrap_err();
        assert_eq!(err.code, "pageOutOfRange");
        assert_eq!(PageRange::parse("6", 5).unwrap_err().code, "pageOutOfRange");
        assert_eq!(
            PageRange::parse("1-3,8-10", 5).unwrap_err().code,
            "pageOutOfRange"
        );
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(
            PageRange::parse("", 5).unwrap_err().code,
            "invalidPageRange"
        );
        assert_eq!(
            PageRange::parse("   ", 5).unwrap_err().code,
            "invalidPageRange"
        );
    }
}
