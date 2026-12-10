use crate::{native_pdf, scan_task::Cancellation};
use parking_lot::Mutex;
use rapidocr_core::{model::PPOCRV5_EN_MOBILE, OcrRuntime, RapidOcr};
use std::{collections::HashMap, sync::OnceLock};

static PAGES: OnceLock<Mutex<HashMap<String, LocalPage>>> = OnceLock::new();

static ENGINE: OnceLock<Mutex<Option<RapidOcr>>> = OnceLock::new();
static LINE_ENGINE: OnceLock<Mutex<Option<RapidOcr>>> = OnceLock::new();

#[derive(Clone)]
pub struct LocalPage {
    pub cache_hit: bool,
    pub date: Option<crate::handwritten_date::DateRead>,
    pub text: String,
    pub date_png: Option<Vec<u8>>,
}

pub(crate) fn recognize(
    image: &image::RgbImage,
    token: &Cancellation,
) -> Result<rapidocr_core::types::OcrOutput, String> {
    recognize_with(image, token, true)
}

/// Re-read an already located line at its original resolution, without
/// shrinking the entire page through the text detector a second time.
pub(crate) fn recognize_line(
    image: &image::RgbImage,
    token: &Cancellation,
) -> Result<rapidocr_core::types::OcrOutput, String> {
    recognize_with(image, token, false)
}

fn recognize_with(
    image: &image::RgbImage,
    token: &Cancellation,
    detect: bool,
) -> Result<rapidocr_core::types::OcrOutput, String> {
    token.check()?;
    let root = native_pdf::resources().join("local-ocr");
    let engine = if detect { &ENGINE } else { &LINE_ENGINE }.get_or_init(Default::default);
    let mut guard = loop {
        token.check()?;
        if let Some(guard) = engine.try_lock() {
            break guard;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    if guard.is_none() {
        let runtime =
            OcrRuntime::load_from(root.join("onnxruntime.dll")).map_err(|e| e.to_string())?;
        let mut cfg = PPOCRV5_EN_MOBILE.config(&root);
        cfg.pipeline.use_cls = false;
        cfg.pipeline.use_det = detect;
        cfg.rec.as_mut().unwrap().return_tokens = !detect;
        cfg.rec.as_mut().unwrap().dict_path = root.join("en-dict.txt");
        cfg.inference.intra_threads = 4;
        cfg.inference.inter_threads = 1;
        *guard = Some(RapidOcr::new_with_runtime(cfg, &runtime).map_err(|e| e.to_string())?);
    }
    let result = guard
        .as_mut()
        .unwrap()
        .run_image_cancellable(image,token.ocr_token())
        .map_err(|e| e.to_string())?;
    token.check()?;
    drop(guard);
    Ok(result)
}

#[cfg(test)]
pub fn text_page(path: &std::path::Path, token: &Cancellation) -> Result<LocalPage, String> {
    text_page_refresh(path, false, token)
}

pub fn text_page_refresh(
    path: &std::path::Path,
    force: bool,
    token: &Cancellation,
) -> Result<LocalPage, String> {
    token.check()?;
    let fingerprint = crate::version_store::hash_file(path)
        .map_err(|e| e.to_string())?
        .1;
    let cache = PAGES.get_or_init(Default::default);
    if !force {
        if let Some(mut page) = cache.lock().get(&fingerprint).cloned() {
            page.cache_hit = true;
            return Ok(page);
        }
    }
    let root = native_pdf::resources().join("local-ocr");
    if !root.join("onnxruntime.dll").is_file() {
        return Err("Chưa có bộ OCR local RapidOCR.".into());
    }
    let page = native_pdf::render_page_cancelled(path, 0, 2.1, 0., 1., token)?;
    let image = image::load_from_memory(&page.png)
        .map_err(|e| e.to_string())?
        .to_rgb8();
    let result = recognize(&image, token)?;
    let date_line = result.lines.iter().find(|line| {
        line.text.trim().to_lowercase().starts_with("ng")
            && line
                .bbox
                .points
                .iter()
                .any(|p| p[0] < image.width() as f32 * 0.4)
            && !line.text.to_lowercase().contains("ban")
            && line
                .bbox
                .points
                .iter()
                .all(|p| p[1] < image.height() as f32 * 0.25)
    });
    let fallback = [
        [0., 0.],
        [image.width() as f32 * 0.6, image.height() as f32 * 0.25],
        [0., 0.],
        [0., 0.],
    ];
    let header = native_pdf::render_page_cancelled(path, 0, 4.2, 0., 0.3, token)?;
    let header = image::load_from_memory(&header.png)
        .map_err(|e| e.to_string())?
        .to_rgb8();
    let mut date = None;
    let date_png = (|| {
        let points = date_line.map(|line| &line.bbox.points).unwrap_or(&fallback);
        let x0 = (points
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min)
            .floor() as u32)
            .saturating_sub(8);
        let y0 = (points
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min)
            .floor() as u32)
            .saturating_sub(8);
        let x1 =
            ((points.iter().map(|p| p[0]).fold(0., f32::max).ceil() as u32) + 8).min(image.width());
        let y1 = ((points.iter().map(|p| p[1]).fold(0., f32::max).ceil() as u32) + 8)
            .min(image.height());
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (x0, y0, x1, y1) = (
            x0 * 2,
            y0 * 2,
            (x1 * 2).min(header.width()),
            (y1 * 2).min(header.height()),
        );
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let crop = image::imageops::crop_imm(&header, x0, y0, x1 - x0, y1 - y0).to_image();
        date = crate::handwritten_date::read(&crop, token).ok().flatten();
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(crop)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .ok()?;
        Some(encoded.into_inner())
    })();
    let page = LocalPage {
        cache_hit: false,
        date,
        text: result
            .lines
            .into_iter()
            .filter(|line| line.score >= 0.8)
            .map(|line| line.text)
            .collect::<Vec<_>>()
            .join("\n"),
        date_png,
    };
    token.check()?;
    if crate::version_store::hash_file(path)
        .map_err(|e| e.to_string())?
        .1
        != fingerprint
    {
        return Err("PDF đã thay đổi khi đang đọc".into());
    }
    let mut pages = cache.lock();
    if pages.len() >= 32 {
        pages.clear();
    }
    pages.insert(fingerprint, page.clone());
    Ok(page)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Requires TENTAMUS_MICRO_CASES and prepared native OCR resources"]
    fn native_metadata_and_date_regions_on_user_cases() {
        let dataset = std::path::PathBuf::from(std::env::var("TENTAMUS_MICRO_CASES").unwrap());
        let cases: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&dataset).unwrap()).unwrap();
        let settings = crate::record_templates::defaults();
        let pdf = settings.templates[2].pdf.as_ref().unwrap();
        for (index, case) in cases.as_array().unwrap().iter().enumerate() {
            let page = text_page(
                std::path::Path::new(case["path"].as_str().unwrap()),
                &Cancellation::default(),
            )
            .unwrap();
            let fields = crate::record_templates::extract_pdf_fields(&page.text, pdf);
            assert!(!fields.analyte.is_empty(), "{}", page.text);
            assert!(!fields.method.is_empty(), "{}", page.text);
            let date = page.date_png.expect("Missing top-left date region");
            std::fs::write(
                dataset
                    .parent()
                    .unwrap()
                    .join(format!("native-date-{index}.png")),
                date,
            )
            .unwrap();
            println!(
                "{} | {} | {} | {}",
                index, fields.analyte, fields.unit, fields.method
            );
        }
    }
}
