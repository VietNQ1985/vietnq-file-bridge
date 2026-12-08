//! Read printed asset labels and their adjacent checkbox pixels locally.
use image::RgbImage;
use rapidocr_core::types::OcrLine;

#[derive(Clone, Debug)]
pub struct Mark {
    pub label: String,
    pub checked: bool,
}

fn blue(p: &image::Rgb<u8>) -> bool {
    p[2] as i16 - p[0] as i16 > 12 && p[2] as i16 - p[1] as i16 > 3 && p[0] < 245
}

// A rectangular printed frame must exist immediately before the OCR label.
// Ink in its interior is evidence; words and model output cannot set the state.
fn state(image: &RgbImage, label_left: u32) -> Option<bool> {
    let (w, h) = image.dimensions();
    if h < 18 || h > 240 || w > 4000 {
        return None;
    }
    let stride = w as usize + 1;
    let mut sums = vec![0u32; stride * (h as usize + 1)];
    for y in 0..h {
        let mut row = 0;
        for x in 0..w {
            let p = image.get_pixel(x, y);
            row += u32::from((p[0] as u32 + p[1] as u32 + p[2] as u32) < 480 && !blue(p));
            sums[(y as usize + 1) * stride + x as usize + 1] =
                sums[y as usize * stride + x as usize + 1] + row;
        }
    }
    let sum = |x: u32, y: u32, r: u32, b: u32| {
        let (x, y, r, b) = (x as usize, y as usize, r as usize, b as usize);
        sums[b * stride + r] + sums[y * stride + x] - sums[y * stride + r] - sums[b * stride + x]
    };
    let mut best = None;
    for size in (h / 3).max(20)..=(h * 7 / 10).min(65) {
        if size >= h || size >= label_left.min(w) {
            continue;
        }
        for x in label_left.saturating_sub(size * 3)..label_left.min(w).saturating_sub(size) {
            for y in 0..=h - size {
                let r = x + size;
                let b = y + size;
                let edge = [
                    sum(x, y, r, y + 3),
                    sum(x, b - 3, r, b),
                    sum(x, y, x + 3, b),
                    sum(r - 3, y, r, b),
                ];
                let minimum = *edge.iter().min().unwrap() as f32 / (3 * size) as f32;
                let mean = edge.iter().sum::<u32>() as f32 / (12 * size) as f32;
                let inside =
                    sum(x + 4, y + 4, r - 4, b - 4) as f32 / ((size - 8) * (size - 8)) as f32;
                if minimum < 0.28 || mean < 0.62 || inside > 0.25 {
                    continue;
                }
                let score = mean - inside * 0.3;
                if best.as_ref().is_none_or(|&(old, _, _, _)| score > old) {
                    best = Some((score, x, y, size));
                }
            }
        }
    }
    let (_, x, y, size) = best?;
    let (mut ink, mut dark, mut faint) = (0, 0, 0);
    for yy in y + 4..y + size - 4 {
        for xx in x + 4..x + size - 4 {
            let p = image.get_pixel(xx, yy);
            ink += usize::from(blue(p));
            dark += usize::from((p[0] as u32 + p[1] as u32 + p[2] as u32) < 480 && !blue(p));
            // Ignore one extra pixel of grey antialiasing beside the frame.
            if xx > x + 4 && xx < x + size - 5 && yy > y + 4 && yy < y + size - 5 {
                faint += usize::from((p[0] as u32 + p[1] as u32 + p[2] as u32) < 690);
            }
        }
    }
    let area = ((size - 8) * (size - 8)) as usize;
    if ink >= 6 || dark * 100 >= area * 8 {
        Some(true)
    } else if ink == 0 && faint * 100 <= ((size - 10) * (size - 10)) as usize * 2 {
        Some(false)
    } else {
        None
    }
}

pub fn read(image: &RgbImage, line: &OcrLine, source: &str) -> Vec<Mark> {
    let Some(alignment) = &line.text_alignment else {
        return vec![];
    };
    let regex = regex::Regex::new(r"\b[A-Z]{2,4}-[A-Z]{2,4}-\d{3,4}\b").unwrap();
    let mut marks = Vec::new();
    for code in regex.find_iter(&line.text) {
        if !source.contains(code.as_str()) {
            continue;
        }
        let tokens: Vec<_> = alignment
            .tokens
            .iter()
            .filter(|t| t.text_range.start < code.end() && t.text_range.end > code.start())
            .collect();
        // Require agreement with the page OCR plus confidence over the whole
        // identifier; punctuation beside a tick can depress one CTC character.
        if tokens.len() < 2
            || tokens.iter().any(|t| t.score < 0.65)
            || tokens.iter().map(|t| t.score).sum::<f32>() / (tokens.len() as f32) < 0.93
        {
            continue;
        }
        let first = tokens[0].x_center * image.width() as f32;
        let step = (tokens[1].x_center - tokens[0].x_center).abs() * image.width() as f32;
        let left = (first - step * 0.6).max(0.0) as u32;
        if let Some(checked) = state(image, left) {
            marks.push(Mark {
                label: code.as_str().into(),
                checked,
            });
        }
    }
    marks
}

pub fn apply(text: &str, marks: &[Mark]) -> String {
    let mut out = text.to_owned();
    for mark in marks {
        let regex = regex::Regex::new(&format!(
            r"(?:\[[ xXvV✓✔]*\]|[☑☐□])\s*{}\b",
            regex::escape(&mark.label)
        ))
        .unwrap();
        let value = format!("[{}] {}", if mark.checked { "x" } else { " " }, mark.label);
        out = regex.replace_all(&out, value.as_str()).into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_and_ink_are_required_for_checkbox_state() {
        let mut image = RgbImage::from_pixel(240, 80, image::Rgb([255; 3]));
        assert_eq!(state(&image, 110), None);
        for y in 30..60 {
            for x in 65..95 {
                if x < 68 || x >= 92 || y < 33 || y >= 57 {
                    image.put_pixel(x, y, image::Rgb([20; 3]));
                }
            }
        }
        assert_eq!(state(&image, 110), Some(false));
        assert_eq!(
            state(&image, 220),
            None,
            "A distant frame is not this label's checkbox"
        );
        for i in 0..15 {
            image.put_pixel(72 + i, 52 - i, image::Rgb([195; 3]));
        }
        assert_eq!(
            state(&image, 110),
            None,
            "A faint mark must not be called unchecked"
        );
        for i in 0..12 {
            image.put_pixel(72 + i, 49 - i, image::Rgb([30, 40, 180]));
        }
        assert_eq!(state(&image, 110), Some(true));
    }
    #[test]
    fn local_states_correct_only_the_same_asset_label() {
        let marks = vec![Mark {
            label: "CT-MB-040".into(),
            checked: true,
        }];
        assert_eq!(
            apply("[ ] CT-MB-040; [ ] CT-MB-069; 26-084156 | 0", &marks),
            "[x] CT-MB-040; [ ] CT-MB-069; 26-084156 | 0"
        );
    }
}
