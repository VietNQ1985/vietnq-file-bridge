use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage};
use lopdf::Document;
use std::io::Cursor;

/// Fast (<50ms) electronic PDF text extractor with strict Scan/Handwriting Guard.
/// Returns `Some(text)` ONLY if the PDF is a genuine text-based electronic PDF
/// without large scanned page images (so handwritten scanned sheets ALWAYS go
/// directly to Gemini Vision without ever losing handwritten ink).
pub fn try_extract_electronic_pdf_text(pdf_bytes: &[u8]) -> Option<String> {
    let doc = Document::load_mem(pdf_bytes).ok()?;
    let pages = doc.get_pages();
    if pages.is_empty() || pages.len() > 60 {
        return None;
    }

    // Scan Guard: if any page contains a large embedded raster image (>= 500x500),
    // treat as scanned/handwritten PDF and let Gemini Vision read it directly!
    for (_obj_id, obj) in doc.objects.iter() {
        if let lopdf::Object::Stream(stream) = obj {
            let is_img = stream
                .dict
                .get(b"Subtype")
                .ok()
                .and_then(|o| o.as_name().ok())
                .map(|s| s == b"Image")
                .unwrap_or(false);
            if is_img {
                let w = stream
                    .dict
                    .get(b"Width")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0);
                let h = stream
                    .dict
                    .get(b"Height")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0);
                if w >= 500 && h >= 500 {
                    return None;
                }
            }
        }
    }

    let mut page_nums: Vec<u32> = pages.keys().copied().collect();
    page_nums.sort_unstable();

    let mut out = String::new();
    let mut total_chars = 0usize;

    for pnum in &page_nums {
        let txt = doc.extract_text(&[*pnum]).ok()?;
        let cleaned: String = txt
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        // A text-heavy page cannot establish coverage for another page.
        if cleaned
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(30)
            .count()
            < 30
        {
            return None;
        }
        total_chars += cleaned.chars().count();
        out.push_str(&format!("=== TRANG {} ===\n{}\n\n", pnum, cleaned));
    }

    let avg_per_page = total_chars / page_nums.len().max(1);
    if total_chars < 220 || avg_per_page < 70 {
        return None;
    }

    Some(out)
}

// Normalize the displayed page before cropping or dropping JPEG metadata/alpha.
pub(crate) fn decode_ocr_image(raw: &[u8]) -> Option<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    if image.color().has_alpha() {
        let mut paper = RgbaImage::from_pixel(image.width(), image.height(), Rgba([255; 4]));
        image::imageops::overlay(&mut paper, &image.into_rgba8(), 0, 0);
        image = DynamicImage::ImageRgba8(paper);
    }
    Some(image)
}

/// Optimize JPEG/PNG image for fast, high-accuracy Gemini Vision OCR:
/// - Resizes longest edge to `max_dim` (e.g. 1280px for M1A/DKKN, 1600px for handwritten scans)
/// - Applies subtle contrast boost (+10%) so ballpoint pen ink & license plates pop crisply
/// - Encodes as crisp JPEG (quality 86) reducing 4 MB phone photos to ~130 KB (20x faster upload)
pub fn optimize_image_for_ocr(
    raw_bytes: &[u8],
    max_dim: u32,
    enhance_contrast: bool,
) -> Option<(Vec<u8>, &'static str)> {
    let img = decode_ocr_image(raw_bytes)?;
    let (w, h) = (img.width(), img.height());
    let longest = w.max(h);

    // Skip re-encoding if already small and no contrast enhancement requested
    if longest <= max_dim && raw_bytes.len() <= 220_000 && !enhance_contrast {
        return None;
    }

    let mut processed = if longest > max_dim {
        img.resize(max_dim, max_dim, FilterType::Triangle)
    } else {
        img
    };

    if enhance_contrast {
        processed = processed.adjust_contrast(10.0);
    }

    let rgb = processed.to_rgb8();
    let mut out = Vec::with_capacity(160_000);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86);
    enc.encode_image(&rgb).ok()?;
    // Only use optimized bytes if actually smaller or resized
    if out.len() < raw_bytes.len() || longest > max_dim {
        Some((out, "image/jpeg"))
    } else {
        None
    }
}

/// Crop the top band (e.g. top 34% header) at higher resolution and stronger contrast
/// so handwritten header dates ("Ngày:", "Ngày kiểm:") and method/form headers are sharp.
pub fn crop_top_band_for_ocr(
    raw_bytes: &[u8],
    top_fraction: f32,
    max_dim: u32,
) -> Option<(Vec<u8>, &'static str)> {
    let img = decode_ocr_image(raw_bytes)?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let frac = top_fraction.clamp(0.15, 0.65);
    let crop_h = ((h as f32 * frac).round() as u32).max(1).min(h);
    let cropped = img.crop_imm(0, 0, w, crop_h);
    let longest = w.max(crop_h);
    let resized = if longest > max_dim {
        cropped.resize(max_dim, max_dim, FilterType::Triangle)
    } else {
        cropped
    };
    let rgb = resized.adjust_contrast(14.0).to_rgb8();
    let mut out = Vec::with_capacity(96_000);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
    enc.encode_image(&rgb).ok()?;
    Some((out, "image/jpeg"))
}

/// Validate an 11-character shipping container code using the official ISO 6346 Check Digit algorithm.
/// Example: "YMLU5322600" -> returns true if the 11th digit matches the weighted modulo-11 check digit.
pub fn validate_iso6346_container(code: &str) -> bool {
    let clean: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.len() != 11 {
        return false;
    }
    let bytes = clean.as_bytes();
    // First 4 must be letters (owner + category U/J/Z), last 7 must be digits
    if !bytes[0..4].iter().all(|b| b.is_ascii_uppercase()) {
        return false;
    }
    if !bytes[4..11].iter().all(|b| b.is_ascii_digit()) {
        return false;
    }

    // ISO 6346 letter values (10..38, skipping multiples of 11: 11, 22, 33)
    fn char_val(b: u8) -> u32 {
        if b.is_ascii_digit() {
            (b - b'0') as u32
        } else {
            let idx = (b - b'A') as u32;
            let mut v = 10 + idx;
            if v >= 11 {
                v += 1;
            }
            if v >= 22 {
                v += 1;
            }
            if v >= 33 {
                v += 1;
            }
            v
        }
    }

    let mut sum = 0u32;
    for i in 0..10 {
        let weight = 1u32 << i; // 2^0 .. 2^9
        sum += char_val(bytes[i]) * weight;
    }
    let check = (sum % 11) % 10;
    let actual = (bytes[10] - b'0') as u32;
    check == actual
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_page_cannot_hide_behind_a_text_heavy_page() {
        let mut doc = Document::load_mem(include_bytes!("../tests/fixtures/embedded.pdf")).unwrap();
        let pages = doc.get_pages();
        let dense = format!(
            "BT /helv 12 Tf ({} ) Tj ET",
            "Sample report 12345 ".repeat(20)
        );
        for id in pages.values() {
            doc.change_page_content(*id, dense.as_bytes().to_vec())
                .unwrap();
        }
        let mut pdf = Vec::new();
        doc.save_to(&mut pdf).unwrap();
        assert!(try_extract_electronic_pdf_text(&pdf)
            .unwrap()
            .contains("=== TRANG 2 ==="));
        doc.change_page_content(pages[&2], b"BT /helv 12 Tf (Page 2) Tj ET".to_vec())
            .unwrap();
        pdf.clear();
        doc.save_to(&mut pdf).unwrap();
        assert!(try_extract_electronic_pdf_text(&pdf).is_none());
    }

    #[test]
    fn transparent_background_preserves_black_ink() {
        let mut img = RgbaImage::new(100, 100);
        for y in 10..30 {
            for x in 10..30 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (jpeg, _) = optimize_image_for_ocr(&png, 50, true).unwrap();
        let pixels = image::load_from_memory(&jpeg).unwrap().to_luma8();
        assert!(pixels.get_pixel(10, 10)[0] < 20);
        assert!(pixels.get_pixel(40, 40)[0] > 235);
    }

    #[test]
    fn phone_orientation_is_applied_before_header_crop() {
        use image::ImageEncoder;
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
        // Little-endian TIFF orientation entry: 6 = rotate 90 degrees clockwise.
        encoder
            .set_exif_metadata(vec![
                73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
            ])
            .unwrap();
        let mut img = image::RgbImage::new(100, 40);
        for (x, _, pixel) in img.enumerate_pixels_mut() {
            if x < 50 {
                *pixel = image::Rgb([255; 3]);
            }
        }
        encoder.encode_image(&img).unwrap();
        let (jpeg, _) = crop_top_band_for_ocr(&bytes, 0.3, 1600).unwrap();
        let header = image::load_from_memory(&jpeg).unwrap().to_luma8();
        assert_eq!(header.dimensions(), (40, 30));
        assert!(header.get_pixel(20, 15)[0] > 235);
    }

    #[test]
    fn crop_top_band_produces_expected_header_jpeg() {
        let img = image::RgbImage::from_pixel(400, 1000, image::Rgb([240, 240, 240]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (jpeg, mime) = crop_top_band_for_ocr(&png, 0.34, 1600).unwrap();
        assert_eq!(mime, "image/jpeg");
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(decoded.width(), 400);
        assert_eq!(decoded.height(), 340);
    }
}
