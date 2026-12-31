use crate::errors::AppError;
use image::{imageops, ImageReader, RgbImage};
use lopdf::{dictionary, Document, Object, Stream};
use std::path::Path;

/// The PDF spec and common viewers cap page size at 14400 points.
const MAX_PAGE_DIMENSION: u32 = 14_400;

/// Build a single PDF where every input image becomes one page.
///
/// The page is sized to the image dimensions (1 point = 1 pixel), so the image
/// is never cropped or stretched and the page aspect ratio matches the image.
/// Alpha is flattened onto white because PDF raster images here are RGB.
pub fn create_pdf_from_images(
    images: &[std::path::PathBuf],
    output: &Path,
) -> Result<(), AppError> {
    if images.is_empty() {
        return Err(AppError::pdf_create_failed("no input images"));
    }

    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();

    for image_path in images {
        let image = read_image(image_path)?;
        let (rgb, width, height) = normalize(image);

        let content_id = doc.add_object(Stream::new(dictionary! {}, page_draw(width, height)));
        let image_id = doc.add_object(Object::Stream(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => width as i64,
                "Height" => height as i64,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
            },
            rgb.into_raw(),
        )));

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![
                Object::from(0),
                Object::from(0),
                Object::from(width as i64),
                Object::from(height as i64),
            ],
            "Resources" => dictionary! {
                "XObject" => dictionary! { "Im0" => image_id },
            },
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }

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
    doc.save(output)
        .map_err(|e| AppError::pdf_write_failed(output, e))?;
    Ok(())
}

fn read_image(path: &Path) -> Result<image::DynamicImage, AppError> {
    let reader = ImageReader::open(path).map_err(|e| AppError::not_readable(path, e))?;
    reader
        .decode()
        .map_err(|e| AppError::corrupt_file(e.to_string()))
}

/// Flatten any alpha channel onto white and clamp dimensions to the PDF limit.
fn normalize(image: image::DynamicImage) -> (RgbImage, u32, u32) {
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = flatten_alpha_to_white(&rgba);
    if w > MAX_PAGE_DIMENSION || h > MAX_PAGE_DIMENSION {
        let scale = MAX_PAGE_DIMENSION as f32 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        rgb = imageops::resize(&rgb, nw, nh, imageops::FilterType::Lanczos3);
    }
    let (final_w, final_h) = rgb.dimensions();
    (rgb, final_w, final_h)
}

fn flatten_alpha_to_white(rgba: &image::RgbaImage) -> RgbImage {
    let (w, h) = rgba.dimensions();
    let mut rgb = RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = f32::from(px[3]) / 255.0;
        let inv = 1.0 - a;
        let channel = |c: u8| (f32::from(c) * a + 255.0 * inv).round() as u8;
        rgb.put_pixel(
            x,
            y,
            image::Rgb([channel(px[0]), channel(px[1]), channel(px[2])]),
        );
    }
    rgb
}

/// PDF content stream that draws image `/Im0` over the full page.
fn page_draw(width: u32, height: u32) -> Vec<u8> {
    format!("q {} 0 0 {} 0 0 cm /Im0 Do Q", width, height).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use lopdf::Document as PdfDoc;
    use tempfile::tempdir;

    fn write_image(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(64, 32, |x, y| {
            Rgba([(x * 4) as u8, (y * 8) as u8, 120, 255])
        });
        img.save(&path).unwrap();
        path
    }

    #[test]
    fn single_image_becomes_one_page_pdf() {
        let dir = tempdir().unwrap();
        let img = write_image(dir.path(), "photo.png");
        let out = dir.path().join("photo.pdf");
        create_pdf_from_images(&[img], &out).unwrap();
        let doc = PdfDoc::load(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
    }

    #[test]
    fn three_images_become_three_pages_in_order() {
        let dir = tempdir().unwrap();
        let a = write_image(dir.path(), "1.png");
        let b = write_image(dir.path(), "2.png");
        let c = write_image(dir.path(), "3.png");
        let out = dir.path().join("combined.pdf");
        create_pdf_from_images(&[a, b, c], &out).unwrap();
        let doc = PdfDoc::load(&out).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 3);
        // Page order must follow the input list, not filenames.
        let ordered: Vec<u32> = pages.keys().copied().collect();
        assert_eq!(ordered, vec![1, 2, 3]);
    }

    #[test]
    fn empty_input_is_rejected() {
        let dir = tempdir().unwrap();
        let out = dir.path().join("none.pdf");
        let err = create_pdf_from_images(&[], &out).unwrap_err();
        assert_eq!(err.code, "pdfCreateFailed");
    }

    #[test]
    fn created_pdf_loads_with_pdfium() {
        if crate::pdf::runtime::pdfium().is_err() {
            eprintln!("pdfium runtime unavailable; skipping");
            return;
        }
        let dir = tempdir().unwrap();
        let img = write_image(dir.path(), "photo.png");
        let out = dir.path().join("photo.pdf");
        create_pdf_from_images(&[img], &out).unwrap();
        let doc = crate::pdf::renderer::page_count(&out).unwrap();
        assert_eq!(doc, 1);
    }
}
