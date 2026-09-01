use super::converters::image_converter::ImageConverter;
use super::converters::pdf_converter::PdfConverter;
use super::converters::Converter;
use super::formats::FileFormat;
use std::collections::BTreeSet;

/// Central place that answers "what can this file become?".
///
/// The UI (and the backend commands) must only ever ask the registry about
/// available target formats — never hardcode per-format `if` chains.
///
/// Capabilities come from registered [`Converter`]s, so adding a converter
/// (PDF, Office, Audio, Video, Archive, OCR) automatically extends the
/// registry without touching UI code.
pub struct ConversionRegistry {
    converters: Vec<Box<dyn Converter>>,
}

impl Default for ConversionRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl ConversionRegistry {
    /// An empty registry (no converters registered yet).
    pub fn empty() -> Self {
        Self {
            converters: Vec::new(),
        }
    }

    /// A registry pre-loaded with every converter shipped in this version.
    pub fn with_defaults() -> Self {
        let mut registry = Self::empty();
        registry.register(ImageConverter::new());
        registry.register(PdfConverter::new());
        registry
    }

    pub fn register(&mut self, converter: Box<dyn Converter>) {
        self.converters.push(converter);
    }

    pub fn converters(&self) -> &[Box<dyn Converter>] {
        &self.converters
    }

    /// All target formats available for the given input format, sorted.
    pub fn available_targets(&self, input: &FileFormat) -> Vec<FileFormat> {
        let mut targets = BTreeSet::new();
        for converter in &self.converters {
            for target in converter.available_targets(input) {
                targets.insert(target);
            }
        }
        targets.into_iter().collect()
    }

    pub fn can_convert(&self, input: &FileFormat, output: &FileFormat) -> bool {
        self.converters
            .iter()
            .any(|converter| converter.can_convert(input, output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_has_the_expected_target_formats() {
        let registry = ConversionRegistry::with_defaults();
        let targets = registry.available_targets(&FileFormat::Png);
        assert_eq!(
            targets,
            vec![
                FileFormat::Jpg,
                FileFormat::Jpeg,
                FileFormat::Webp,
                FileFormat::Bmp,
                FileFormat::Pdf
            ]
        );
        assert!(registry.can_convert(&FileFormat::Png, &FileFormat::Jpg));
        assert!(registry.can_convert(&FileFormat::Png, &FileFormat::Pdf));
        assert!(!registry.can_convert(&FileFormat::Png, &FileFormat::Png));
    }

    #[test]
    fn pdf_can_be_converted_to_images() {
        let registry = ConversionRegistry::with_defaults();
        assert_eq!(
            registry.available_targets(&FileFormat::Pdf),
            vec![FileFormat::Png, FileFormat::Jpg]
        );
        assert!(registry.can_convert(&FileFormat::Pdf, &FileFormat::Png));
        assert!(registry.can_convert(&FileFormat::Pdf, &FileFormat::Jpg));
        assert!(!registry.can_convert(&FileFormat::Pdf, &FileFormat::Pdf));
    }

    #[test]
    fn every_implemented_format_can_be_converted_somewhere() {
        let registry = ConversionRegistry::with_defaults();
        for input in FileFormat::ALL {
            assert!(
                !registry.available_targets(&input).is_empty(),
                "expected {} to have at least one target",
                input
            );
        }
    }

    #[test]
    fn unknown_formats_return_an_empty_list() {
        // A registry with no converter must never panic and reports no targets.
        let registry = ConversionRegistry::empty();
        assert!(registry.available_targets(&FileFormat::Png).is_empty());
        assert!(!registry.can_convert(&FileFormat::Png, &FileFormat::Jpg));
    }
}
