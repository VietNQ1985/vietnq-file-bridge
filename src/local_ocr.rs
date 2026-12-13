use crate::{native_pdf, scan_task::Cancellation};
use parking_lot::Mutex;
use rapidocr_core::{model::PPOCRV5_EN_MOBILE, OcrRuntime, RapidOcr};
use std::{collections::HashMap, sync::OnceLock};

#[path = "micro_column.rs"]
mod micro_column;

static PAGES: OnceLock<Mutex<HashMap<String, LocalPage>>> = OnceLock::new();

static ENGINE: OnceLock<Mutex<Option<RapidOcr>>> = OnceLock::new();
static HEADER_ENGINE: OnceLock<Mutex<Option<RapidOcr>>> = OnceLock::new();
static LINE_ENGINE: OnceLock<Mutex<Option<RapidOcr>>> = OnceLock::new();

#[derive(Clone)]
pub struct LocalPage {
    pub cache_hit: bool,
    pub header_only: bool,
    pub date: Option<crate::handwritten_date::DateRead>,
    pub text: String,
    pub regions: crate::micro_regions::Regions,
    pub date_png: Option<Vec<u8>>,
    pub printed_codes: Vec<String>,
    pub pen_samples: Vec<micro_column::PenSample>,
}

#[derive(Clone, Copy)]
enum Pass {
    Page,
    Line,
    Header,
}

pub(crate) fn recognize(
    image: &image::RgbImage,
    token: &Cancellation,
) -> Result<rapidocr_core::types::OcrOutput, String> {
    recognize_with(image, token, Pass::Page)
}

/// Re-read an already located line at its original resolution, without
/// shrinking the entire page through the text detector a second time.
pub(crate) fn recognize_line(
    image: &image::RgbImage,
    token: &Cancellation,
) -> Result<rapidocr_core::types::OcrOutput, String> {
    recognize_with(image, token, Pass::Line)
}

fn recognize_with(
    image: &image::RgbImage,
    token: &Cancellation,
    pass: Pass,
) -> Result<rapidocr_core::types::OcrOutput, String> {
    token.check()?;
    let root = native_pdf::resources().join("local-ocr");
    let pool = match pass {
        Pass::Page => &ENGINE,
        Pass::Line => &LINE_ENGINE,
        Pass::Header => &HEADER_ENGINE,
    };
    let engine = pool.get_or_init(Default::default);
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
        // The default 736 px minimum side needlessly magnifies a narrow
        // header. Keep the original aspect ratio and cap the long side.
        let detect = !matches!(pass, Pass::Line);
        if matches!(pass, Pass::Header) {
            let det = cfg.det.as_mut().unwrap();
            det.limit_type = rapidocr_core::config::LimitType::Max;
            det.limit_side_len = 1280;
        }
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
        .run_image_cancellable(image, token.ocr_token())
        .map_err(|e| e.to_string())?;
    token.check()?;
    drop(guard);
    Ok(result)
}

#[cfg(test)]
pub fn text_page(path: &std::path::Path, token: &Cancellation) -> Result<LocalPage, String> {
    let hash = crate::version_store::hash_file(path)
        .map_err(|e| e.to_string())?
        .1;
    text_page_refresh(path, &hash, false, None, token)
}

// Repair line breaks introduced by the OCR detector only within the form
// heading. Do not infer an organism from a method or rewrite sample codes.
pub(crate) fn micro_header(text: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;
    static SPLIT_TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(clostridium|bacillus|staphylococcus|escherichia|listeria|vibrio|pseudomonas|[cbselvp]\.)[ \t]*\r?\n[ \t]*(perfringens|botulinum|cereus|aureus|coli|monocytogenes|parahaemolyticus|cholerae|aeruginosa)\b"
    ).unwrap()
    });
    static ISO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:ISO|IS0|1SO|lSO)\s*([0-9]{3,6})(?:\s*[-–—]\s*([0-9]{1,2})\b)?(?:\s*:\s*((?:19|20)[0-9]{2}))?\b"
    ).unwrap()
    });
    static AOAC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bAOAC\s*([0-9]{3,4})\s*\.\s*([0-9]{2})\b").unwrap());
    static FDA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\bFDA\s*[/.\-]?\s*BAM\s*Chapter\s*([0-9]{1,2}[a-z]?)\s*:\s*((?:19|20)[0-9]{2})\b",
        )
        .unwrap()
    });
    let end = text
        .match_indices('\n')
        .nth(24)
        .map_or(text.len(), |(n, _)| n);
    let (head, tail) = text.split_at(end);
    static MODE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?im)^(?:Đ|D)INH[ \t]+LU[Q0]NG\b").unwrap());
    let head = MODE.replace_all(head, "DINH LUONG");
    let head = SPLIT_TITLE.replace_all(&head, "$1 $2");
    let head = ISO.replace_all(&head, |m: &regex::Captures<'_>| {
        let mut method = format!("ISO {}", &m[1]);
        if let Some(part) = m.get(2) {
            method.push('-');
            method.push_str(part.as_str());
        }
        if let Some(year) = m.get(3) {
            method.push(':');
            method.push_str(year.as_str());
        }
        method
    });
    let head = AOAC.replace_all(&head, "AOAC $1.$2");
    let head = FDA.replace_all(&head, "FDA/BAM Chapter $1:$2");
    format!("{head}{tail}")
}

fn date_label(text: &str) -> bool {
    let s = crate::record_templates::fold_vi_ascii(text);
    (s.starts_with("ng") || s.starts_with("date"))
        && ![
            "ban hanh",
            "nguoi",
            "ngay doc",
            "chuan bi",
            "tham tra",
            "phe duyet",
            "hieu luc",
            "sua doi",
        ]
        .iter()
        .any(|word| s.contains(word))
}

pub fn text_page_refresh(
    path: &std::path::Path,
    fingerprint: &str,
    force: bool,
    template: Option<&crate::record_templates::Pdf>,
    token: &Cancellation,
) -> Result<LocalPage, String> {
    token.check()?;
    let key = format!("{}:{fingerprint}", template.is_some());
    let cache = PAGES.get_or_init(Default::default);
    if force {
        cache.lock().remove(&format!("true:{fingerprint}"));
    } else {
        let pages = cache.lock();
        let full_key = format!("false:{fingerprint}");
        if let Some(mut page) = pages.get(&key).or_else(|| pages.get(&full_key)).cloned() {
            page.cache_hit = true;
            return Ok(page);
        }
    }
    let root = native_pdf::resources().join("local-ocr");
    if !root.join("onnxruntime.dll").is_file() {
        return Err("Chưa có bộ OCR local RapidOCR.".into());
    }
    let (image, _, _) = native_pdf::render_rgb(path, 0, 2.1, 0., 1., token)?;
    let mut header_only = false;
    let mut first = None;
    let mut table_unit = None;
    if let Some(template) = template {
        let region = image::imageops::crop_imm(
            &image,
            0,
            0,
            image.width(),
            (image.height() * 20 / 100).max(1),
        )
        .to_image();
        if let Ok(output) = recognize_with(&region, token, Pass::Header) {
            let text = output
                .lines
                .iter()
                .filter(|line| line.score >= 0.8)
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let fields =
                crate::record_templates::extract_pdf_fields(&micro_header(&text), template);
            if !fields.analyte.is_empty()
                && fields.mode == "DL"
                && fields.unit.is_empty()
                && fields.method.chars().any(|c| c.is_ascii_digit())
            {
                table_unit = micro_column::repeated_unit(&image, token);
            }
            if !fields.analyte.is_empty()
                && (fields.mode == "DT"
                    || (fields.mode == "DL" && (!fields.unit.is_empty() || table_unit.is_some())))
                && fields.method.chars().any(|c| c.is_ascii_digit())
                && output.lines.iter().any(|line| date_label(&line.text))
            {
                header_only = true;
                first = Some(output);
            }
        }
    }
    token.check()?;
    let result = match first {
        Some(output) => output,
        None => recognize(&image, token)?,
    };
    let date_line = result.lines.iter().find(|line| {
        date_label(&line.text)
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
    let missing_label = date_line.is_none();
    let fallback = [
        [0., 0.],
        [image.width() as f32 * 0.6, image.height() as f32 * 0.25],
        [0., 0.],
        [0., 0.],
    ];
    let (header, _, _) = native_pdf::render_rgb(path, 0, 4.2, 0., 0.3, token)?;
    let mut date = None;
    let mut regions = crate::micro_regions::Regions::locate(&result, &image);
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
        let mut crop = image::imageops::crop_imm(&header, x0, y0, x1 - x0, y1 - y0).to_image();
        date = crate::handwritten_date::read(&crop, token).ok().flatten();
        // Some scans put the printed label and handwritten value in distinct
        // boxes. Retry only the same row, never the next dated section.
        if date_line.is_some() && date.is_none() && x1 - x0 < header.width() / 4 {
            let right = (x0 + header.width() / 3).min(header.width() / 2);
            if right > x1 {
                crop = image::imageops::crop_imm(&header, x0, y0, right - x0, y1 - y0).to_image();
                date = crate::handwritten_date::read(&crop, token).ok().flatten();
                if let Some(d) = &mut date {
                    d.requires_review = true;
                }
            }
        }
        if date_line.is_none() {
            if let Some(d) = &mut date {
                d.requires_review = true;
            }
        }
        // Keep the wide local fallback for manual review only.
        let localized = !missing_label && crop.width() <= header.width()/2
            && crop.height() <= header.height()/5 && crop.width() >= crop.height();
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(crop)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .ok()?;
        if localized {
            regions.date = Some(encoded.get_ref().clone());
        }
        Some(encoded.into_inner())
    })();
    token.check()?;
    if header_only && (date.is_none() || missing_label) {
        return text_page_refresh(path, fingerprint, false, None, token);
    }
    let samples = micro_column::scan(&image, token)?;
    let page = LocalPage {
        printed_codes: samples.printed,
        pen_samples: samples.pen,
        cache_hit: false,
        header_only,
        date,
        text: result
            .lines
            .into_iter()
            .filter(|line| line.score >= 0.8)
            .map(|line| line.text)
            .chain(table_unit.filter(|_| header_only).map(str::to_owned))
            .collect::<Vec<_>>()
            .join("\n"),
        regions,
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
        if let Some(old) = pages.keys().next().cloned() {
            pages.remove(&old);
        }
    }
    pages.insert(key, page.clone());
    Ok(page)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_header_recovers_fragments_without_changing_body() {
        let settings = crate::record_templates::defaults();
        let pdf = settings.templates[2].pdf.as_ref().unwrap();
        for (title, analyte, method) in [
            (
                "Clostridium\nperfringens (CFU)\nIS0 15213 – 2 : 2023",
                "Clostridium perfringens",
                "ISO 15213-2-2023",
            ),
            (
                "Bacillus\ncereus (CFU)\nAOAC 980 . 31",
                "Bacillus cereus",
                "AOAC 980.31",
            ),
            (
                "Staphylococcus\naureus (MPN)\nFDA / BAM Chapter12 : 2016",
                "S.aureus",
                "FDA-BAM Chapter 12-2016",
            ),
            ("COLIFORM (MPN)\nISO4831:2006", "Coliforms", "ISO 4831-2006"),
        ] {
            let text = micro_header(&format!("ĐỊNH LƯỢNG {title}\nNgày: 01/12/2026"));
            let fields = crate::record_templates::extract_pdf_fields(&text, pdf);
            assert_eq!(fields.analyte, analyte);
            assert_eq!(fields.method, method);
        }
        let fragmented = micro_header("DINH LUQNG BACILLUS\nCEREUS (CFU)\nAOAC 980 . 31");
        let repaired = crate::record_templates::extract_pdf_fields(&fragmented, pdf);
        assert_eq!(repaired.mode, "DL");
        assert_eq!(repaired.method, "AOAC 980.31");
        assert_eq!(repaired.analyte, "Bacillus cereus");
        let body = format!("{}IS0 4831 : 2006\n26-084883", "dòng\n".repeat(25));
        assert_eq!(micro_header(&body), body);
        assert!(date_label("Ngày kiểm:"));
        for label in [
            "Ngày chuẩn bị môi trường",
            "Ngày thẩm tra",
            "Ngày ban hành",
            "Người kiểm",
        ] {
            assert!(!date_label(label));
        }
    }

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
