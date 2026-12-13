//! Only OCR-located fields are eligible. Never use a whole header as a substitute.
use crate::{native_pdf, scan_task::Cancellation};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Line(u32, u32, u32, u32);

#[derive(Clone, Default)]
pub(crate) struct Regions {
    pub date: Option<Vec<u8>>,
    printed: HashMap<&'static str, Line>,
}

impl Regions {
    pub fn locate(output: &rapidocr_core::types::OcrOutput, image: &image::RgbImage) -> Self {
        let mut regions = Self::default();
        for line in &output.lines {
            if line.score >= 0.5 {
                regions.add_line(&line.text, &line.bbox.points, image.dimensions());
            }
        }
        regions
    }

    fn add_line(&mut self, text: &str, points: &[[f32; 2]], (w, h): (u32, u32)) {
        let bounds = |n: usize, size: u32| {
            let lo = points
                .iter()
                .map(|p| p[n])
                .fold(f32::INFINITY, f32::min)
                .floor() as u32;
            let hi = points.iter().map(|p| p[n]).fold(0., f32::max).ceil() as u32;
            (lo.saturating_sub(3), hi.saturating_add(3).min(size))
        };
        let (x, r) = bounds(0, w);
        let (y, b) = bounds(1, h);
        if r <= x || b <= y || b > h / 5 || b - y > h / 20 || r - x > w * 4 / 5 {
            return;
        }
        let s = crate::record_templates::fold_vi_ascii(text);
        let line = Line(x, y, r - x, b - y);
        let mut add = |key| {
            self.printed.entry(key).or_insert(line);
        };
        let mode = [
            "dinh lu",
            "dinh tinh",
            "phat hien",
            "enumeration",
            "detection",
            "quantitative",
            "qualitative",
        ]
        .iter()
        .any(|p| s.contains(p));
        let unit = ["cfu", "mpn", "mnp"].iter().any(|p| s.contains(p));
        if mode {
            add("mode");
        }
        if unit {
            add("unit");
        }
        if mode || unit || s.contains("chi tieu") || s.contains("analyte") {
            add("analyte");
        }
        if [
            "iso",
            "is0",
            "1so",
            "lso",
            "aoac",
            "tcvn",
            "fda",
            "bam",
            "phuong phap",
            "method",
        ]
        .iter()
        .any(|p| s.starts_with(p))
        {
            add("method");
        }
        if s.starts_with("tm/") || s.starts_with("tm-mb") || s.starts_with("tm mb") {
            add("formCode");
        }
    }

    pub fn contains(&self, field: &str) -> bool {
        if field == "date" {
            self.date.is_some()
        } else {
            self.printed.contains_key(field)
        }
    }

    pub fn cache_key(&self, fields: &[String]) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for field in fields {
            if field == "date" {
                hash.update(self.date.as_deref().unwrap_or_default());
            } else if let Some(Line(x, y, w, h)) = self.printed.get(field.as_str()) {
                for n in [x, y, w, h] {
                    hash.update(n.to_le_bytes());
                }
            }
        }
        format!("{:x}", hash.finalize())
    }

    pub fn request(&self, path: &Path, fields: &[String], token: &Cancellation) -> Result<Value> {
        ensure!(!fields.is_empty(), "Không xác định được vùng cần đọc");
        let mut parts = vec![];
        let mut labels = vec![];
        let mut printed = Vec::<(Line, Vec<&str>)>::new();
        for field in fields {
            if field == "date" {
                let bytes = self
                    .date
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("Thiếu vùng ngày"))?;
                let date =
                    image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.to_rgb8();
                let (w, h) = date.dimensions();
                ensure!(w <= 1600 && h <= 240 && w >= h, "Vùng ngày không đủ hẹp");
                // The local recognizer pads by eight pixels per side at half the resolution.
                let trim = 16.min(h / 7);
                let tight = image::imageops::crop_imm(&date, 0, trim, w, h - 2 * trim).to_image();
                parts.push(encode(tight)?);
                labels.push("date".to_string());
            } else {
                let area = self
                    .printed
                    .get(field.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Thiếu vùng {field}"))?;
                if let Some((_, keys)) = printed.iter_mut().find(|(line, _)| line == area) {
                    keys.push(field);
                } else {
                    printed.push((*area, vec![field]));
                }
            }
        }
        if !printed.is_empty() {
            // Render at exactly the same scale as local OCR. No full page is ever encoded.
            let (image, _, _) =
                native_pdf::render_rgb(path, 0, 2.1, 0., 1., token).map_err(anyhow::Error::msg)?;
            for (Line(x, y, w, h), keys) in printed {
                token.check().map_err(anyhow::Error::msg)?;
                ensure!(
                    x + w <= image.width()
                        && y + h <= image.height() / 5
                        && h <= image.height() / 20
                        && w <= image.width() * 4 / 5,
                    "Vùng in không hợp lệ"
                );
                parts.push(encode(
                    image::imageops::crop_imm(&image, x, y, w, h).to_image(),
                )?);
                labels.push(keys.join(", "));
            }
        }
        let instructions = labels
            .iter()
            .enumerate()
            .map(|(i, n)| format!("Image {}: {n}.", i + 1))
            .collect::<Vec<_>>()
            .join(" ");
        parts.push(json!({"text":format!("Read only these fields. {instructions} Do not guess or complete missing digits.")}));
        Ok(Value::Array(parts))
    }
}

fn encode(image: image::RgbImage) -> Result<Value> {
    let mut png = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgb8(image).write_to(&mut png, image::ImageFormat::Png)?;
    Ok(crate::record_intelligence::encode_page_image_sized(
        png.get_ref(),
        1600,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_anchored_header_lines_can_leave_the_machine() {
        let mut r = Regions::default();
        let dims = (1000, 1500);
        r.add_line("Sample data", &[[30., 60.], [400., 90.]], dims);
        r.add_line("ISO 123", &[[30., 600.], [400., 630.]], dims);
        r.add_line("ISO 123", &[[30., 60.], [400., 230.]], dims);
        r.add_line("ISO 123", &[[30., 60.], [995., 90.]], dims);
        assert!(r.printed.is_empty());
        r.add_line("ISO 123", &[[30., 60.], [400., 90.]], dims);
        assert_eq!(r.printed["method"], Line(27, 57, 376, 36));
        assert_eq!(r.printed.len(), 1);
        assert!(!r.contains("date"));
    }

    #[test]
    fn metadata_uses_a_single_small_crop_and_ignores_unrequested_lines() {
        use base64::Engine;
        let mut r = Regions::default();
        let dims = (1000, 1500);
        r.add_line("Định lượng (CFU)", &[[32., 60.], [390., 90.]], dims);
        r.add_line("ISO 123", &[[60., 110.], [380., 142.]], dims);
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/micro-rename-scan.pdf");
        let parts = r
            .request(
                &path,
                &["mode".into(), "unit".into()],
                &Cancellation::default(),
            )
            .unwrap();
        assert_eq!(parts.as_array().unwrap().len(), 2);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(parts[0]["inlineData"]["data"].as_str().unwrap())
            .unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert!(decoded.width() <= 364 && decoded.height() <= 36);
        assert_eq!(
            parts[1]["text"],
            "Read only these fields. Image 1: mode, unit. Do not guess or complete missing digits."
        );
        assert!(r
            .request(&path, &["date".into()], &Cancellation::default())
            .is_err());
    }
}
