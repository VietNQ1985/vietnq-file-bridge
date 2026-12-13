//! Small, embedded digit CNN. Image evidence and calendar constraints only.
use crate::{native_pdf, scan_task::Cancellation};
use image::RgbImage;
use ort::{session::Session, value::Tensor};
use parking_lot::Mutex;
use rapidocr_core::OcrRuntime;
use std::{collections::HashMap, sync::OnceLock};

#[path = "mono_date.rs"]
mod mono_date;

static MODEL: OnceLock<Mutex<Option<Session>>> = OnceLock::new();

#[derive(Clone, Debug)]
pub struct DateRead {
    pub date: String,
    pub confidence: f32,
    pub requires_review: bool,
}

#[derive(Clone)]
struct Mask {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}
impl Mask {
    fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Self {
        let mut pixels = Vec::with_capacity(w * h);
        for row in y..y + h {
            pixels.extend_from_slice(&self.pixels[row * self.w + x..row * self.w + x + w]);
        }
        Self { w, h, pixels }
    }
    fn tight(&self) -> Option<Self> {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0, 0);
        for (i, &v) in self.pixels.iter().enumerate() {
            if v != 0 {
                x0 = x0.min(i % self.w);
                x1 = x1.max(i % self.w);
                y0 = y0.min(i / self.w);
                y1 = y1.max(i / self.w);
            }
        }
        (x0 <= x1 && y0 <= y1).then(|| self.crop(x0, y0, x1 - x0 + 1, y1 - y0 + 1))
    }
}

struct Blob {
    x: usize,
    y: usize,
    mask: Mask,
}
fn components(mask: &Mask) -> Vec<Blob> {
    let mut visited = vec![false; mask.pixels.len()];
    let mut blobs = Vec::new();
    for start in 0..mask.pixels.len() {
        if visited[start] || mask.pixels[start] == 0 {
            continue;
        }
        visited[start] = true;
        let mut points = vec![start];
        let mut next = 0;
        let (mut x0, mut y0, mut x1, mut y1) = (mask.w, mask.h, 0, 0);
        while next < points.len() {
            let i = points[next];
            next += 1;
            let (x, y) = (i % mask.w, i / mask.w);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for yy in y.saturating_sub(1)..=(y + 1).min(mask.h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(mask.w - 1) {
                    let j = yy * mask.w + xx;
                    if !visited[j] && mask.pixels[j] != 0 {
                        visited[j] = true;
                        points.push(j);
                    }
                }
            }
        }
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        if points.len() <= 10 || h as f32 <= mask.h as f32 * 0.25 || w > h * 3 {
            continue;
        }
        let mut pixels = vec![0; w * h];
        for p in points {
            pixels[(p / mask.w - y0) * w + p % mask.w - x0] = 255;
        }
        blobs.push(Blob {
            x: x0,
            y: y0,
            mask: Mask { w, h, pixels },
        });
    }
    blobs.sort_by_key(|b| b.x);
    blobs
}

fn pen_mask(image: &RgbImage, blue_delta: i16) -> Option<(Mask, bool)> {
    pen_channels(image, blue_delta, 3)
}

fn pen_channels(image: &RgbImage, blue_delta: i16, green_delta: i16) -> Option<(Mask, bool)> {
    ink_mask(image, blue_delta, green_delta, None)
}

fn ink_mask(
    image: &RgbImage,
    blue_delta: i16,
    green_delta: i16,
    max_ink: Option<u8>,
) -> Option<(Mask, bool)> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w == 0 || h == 0 || w * h > 4_000_000 {
        return None;
    }
    let blue: Vec<u8> = image
        .pixels()
        .map(|p| {
            let [r, g, b] = p.0;
            if b as i16 - r as i16 > blue_delta
                && b as i16 - g as i16 > green_delta
                && max_ink.map_or(r < 245, |limit| r.min(g) <= limit)
            {
                255
            } else {
                0
            }
        })
        .collect();
    let is_blue = blue.iter().filter(|&&v| v != 0).count() > 40;
    let pixels = if is_blue {
        blue
    } else {
        image
            .pixels()
            .map(|p| {
                if (p[0] as u32 + p[1] as u32 + p[2] as u32) < 435 {
                    255
                } else {
                    0
                }
            })
            .collect()
    };
    let mask = Mask { w, h, pixels };
    // A nearby protocol value below the header must not become part of the date.
    let rows: Vec<usize> = (0..h)
        .filter(|&y| {
            mask.pixels[y * w..(y + 1) * w]
                .iter()
                .filter(|&&v| v != 0)
                .count()
                > 3
        })
        .collect();
    let mut group: Vec<usize> = Vec::new();
    for y in rows.into_iter().chain(std::iter::once(h + 7)) {
        if group.last().is_some_and(|&last| y > last + 6) {
            if group.len() > 8 {
                let first = group[0].saturating_sub(1);
                let last = (group[group.len() - 1] + 2).min(h);
                return mask
                    .crop(0, first, w, last - first)
                    .tight()
                    .map(|m| (m, is_blue));
            }
            group.clear();
        }
        group.push(y);
    }
    None
}

// Area resampling preserves thin pen strokes; normalize each digit's aspect
// separately from the date line. A narrow "1" retains its natural width.
fn normalize(mask: &Mask) -> Option<Vec<f32>> {
    let m = mask.tight()?;
    let width = if m.w as f64 / m.h as f64 > 0.25 {
        18
    } else {
        ((m.w as f64 * 20. / m.h as f64).round() as usize).max(3)
    };
    let mut canvas = [0f32; 28 * 28];
    for oy in 0..20 {
        for ox in 0..width {
            let (xa, xb) = (
                ox as f64 * m.w as f64 / width as f64,
                (ox + 1) as f64 * m.w as f64 / width as f64,
            );
            let (ya, yb) = (
                oy as f64 * m.h as f64 / 20.,
                (oy + 1) as f64 * m.h as f64 / 20.,
            );
            let mut sum = 0.;
            for y in ya.floor() as usize..(yb.ceil() as usize).min(m.h) {
                for x in xa.floor() as usize..(xb.ceil() as usize).min(m.w) {
                    sum += m.pixels[y * m.w + x] as f64
                        * (xb.min(x as f64 + 1.) - xa.max(x as f64)).max(0.)
                        * (yb.min(y as f64 + 1.) - ya.max(y as f64)).max(0.);
                }
            }
            canvas[(oy + 4) * 28 + (28 - width) / 2 + ox] =
                (sum / ((xb - xa) * (yb - ya))).round() as f32;
        }
    }
    let mass: f32 = canvas.iter().sum();
    if mass <= 0. {
        return None;
    }
    let cx: f32 = canvas
        .iter()
        .enumerate()
        .map(|(i, &v)| (i % 28) as f32 * v)
        .sum::<f32>()
        / mass;
    let cy: f32 = canvas
        .iter()
        .enumerate()
        .map(|(i, &v)| (i / 28) as f32 * v)
        .sum::<f32>()
        / mass;
    let (dx, dy) = (
        ((14. - cx) * 32.).round() / 32.,
        ((14. - cy) * 32.).round() / 32.,
    );
    let mut normalized = vec![0.; 28 * 28];
    for y in 0..28 {
        for x in 0..28 {
            let (xx, yy) = (x as f32 - dx, y as f32 - dy);
            let (ix, iy) = (xx.floor() as i32, yy.floor() as i32);
            let mut value = 0.;
            for sy in iy..=iy + 1 {
                for sx in ix..=ix + 1 {
                    if (0..28).contains(&sx) && (0..28).contains(&sy) {
                        value += canvas[sy as usize * 28 + sx as usize]
                            * (1. - (xx - sx as f32).abs()).max(0.)
                            * (1. - (yy - sy as f32).abs()).max(0.);
                    }
                }
            }
            normalized[y * 28 + x] = (value / 255. - 0.1307) / 0.3081;
        }
    }
    Some(normalized)
}

pub(crate) fn digit_scores(
    images: Vec<image::GrayImage>,
    token: &Cancellation,
) -> Result<Vec<[f32; 10]>, String> {
    let masks = images
        .into_iter()
        .map(|img| Mask {
            w: img.width() as usize,
            h: img.height() as usize,
            pixels: img.into_raw(),
        })
        .collect::<Vec<_>>();
    infer(&masks, token)
}

fn infer(crops: &[Mask], token: &Cancellation) -> Result<Vec<[f32; 10]>, String> {
    let mutex = MODEL.get_or_init(Default::default);
    let mut model = loop {
        token.check()?;
        if let Some(guard) = mutex.try_lock() {
            break guard;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    if model.is_none() {
        let root = native_pdf::resources().join("local-ocr");
        let runtime =
            OcrRuntime::load_from(root.join("onnxruntime.dll")).map_err(|e| e.to_string())?;
        *model = Some(
            Session::builder(runtime.environment())
                .map_err(|e| e.to_string())?
                .with_intra_threads(2)
                .map_err(|e| e.to_string())?
                .with_inter_threads(1)
                .map_err(|e| e.to_string())?
                .commit_from_file(root.join("digits-cnn.onnx"))
                .map_err(|e| e.to_string())?,
        );
    }
    let mut result = Vec::with_capacity(crops.len());
    for chunk in crops.chunks(128) {
        token.check()?;
        let data: Vec<f32> = chunk
            .iter()
            .map(normalize)
            .collect::<Option<Vec<_>>>()
            .ok_or("Vùng chữ số trống")?
            .into_iter()
            .flatten()
            .collect();
        let tensor =
            Tensor::from_array(([chunk.len(), 1, 28, 28], data)).map_err(|e| e.to_string())?;
        let out = model
            .as_mut()
            .unwrap()
            .run(ort::inputs![tensor])
            .map_err(|e| e.to_string())?;
        let view = out[0]
            .try_extract_array::<f32>()
            .map_err(|e| e.to_string())?;
        if view.shape() != [chunk.len(), 10] {
            return Err("Model chữ số không đúng định dạng".into());
        }
        let flat: Vec<f32> = view.iter().copied().collect();
        for row in flat.chunks_exact(10) {
            let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let mut p = [0.; 10];
            for (i, &v) in row.iter().enumerate() {
                p[i] = (v - max).exp();
            }
            let sum: f32 = p.iter().sum();
            if !sum.is_finite() || sum <= 0. {
                return Err("Model chữ số trả kết quả không hợp lệ".into());
            }
            for v in &mut p {
                *v /= sum;
            }
            result.push(p);
        }
        token.check()?;
    }
    Ok(result)
}

fn variants(blobs: &[Mask], count: usize) -> Vec<(Vec<Mask>, f64)> {
    if blobs.len() == count {
        return vec![(blobs.to_vec(), 0.)];
    }
    let mut output = Vec::new();
    if blobs.len() + 1 == count {
        for (j, blob) in blobs.iter().enumerate() {
            if (blob.w as f64) < blob.h as f64 * 0.5 {
                continue;
            }
            for cut in ((blob.w as f64 * 0.22) as usize).max(3)
                ..((blob.w as f64 * 0.78) as usize).min(blob.w.saturating_sub(3))
            {
                let left = blob.crop(0, 0, cut, blob.h);
                let right = blob.crop(cut, 0, blob.w - cut, blob.h);
                if [&left, &right]
                    .iter()
                    .any(|m| m.pixels.iter().filter(|&&v| v != 0).count() < 15)
                {
                    continue;
                }
                let ink = (0..blob.h)
                    .filter(|&y| blob.pixels[y * blob.w + cut] != 0)
                    .count();
                let mut parts = blobs[..j].to_vec();
                parts.extend([left, right]);
                parts.extend_from_slice(&blobs[j + 1..]);
                output.push((parts, -0.04 * ink as f64));
            }
        }
    }
    output
}

#[derive(Clone)]
struct Reading {
    score: f64,
    number: u32,
    probabilities: Vec<f32>,
}
fn values(p: &[[f32; 10]], low: u32, high: u32, penalty: f64) -> Vec<Reading> {
    let mut readings = Vec::new();
    for number in low..=high {
        let chars = format!("{number:0width$}", width = p.len());
        if chars.len() != p.len() {
            continue;
        }
        let probabilities: Vec<f32> = chars
            .bytes()
            .enumerate()
            .map(|(i, c)| p[i][(c - b'0') as usize])
            .collect();
        let score = probabilities
            .iter()
            .map(|&v| (v as f64).max(1e-8).ln())
            .sum::<f64>()
            + penalty;
        readings.push(Reading {
            score,
            number,
            probabilities,
        });
    }
    readings.sort_by(|a, b| b.score.total_cmp(&a.score));
    readings.truncate(4);
    readings
}

fn decode(
    blobs: &[Blob],
    is_blue: bool,
    token: &Cancellation,
) -> Result<Option<(f64, DateRead)>, String> {
    if blobs.len() < 6 || blobs.len() > 12 {
        return Ok(None);
    }
    let height = blobs.iter().map(|b| b.y + b.mask.h).max().unwrap_or(1) as f64;
    let mut separators: Vec<_> = blobs
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let (w, h, y) = (b.mask.w as f64, b.mask.h as f64, b.y as f64);
            (w < h * 0.4 && h > height * 0.65 && y < height * 0.3)
                .then_some((y / height + (1. - h / height) * 0.7, i))
        })
        .collect();
    separators.sort_by(|a, b| a.0.total_cmp(&b.0));
    let groups: Vec<&[Blob]> = if separators.len() >= 2 {
        let (a, b) = (
            separators[0].1.min(separators[1].1),
            separators[0].1.max(separators[1].1),
        );
        vec![&blobs[..a], &blobs[a + 1..b], &blobs[b + 1..]]
    } else if blobs.len() == 8 {
        // Dotted separators may have been removed as small noise.
        vec![&blobs[..2], &blobs[2..4], &blobs[4..]]
    } else {
        return Ok(None);
    };
    // A year written as dd/mm/yy is a suggestion only. Never infer a
    // shortened year from six undelimited digits or from a partial segment.
    let short_year = separators.len() >= 2 && groups[2].len() == 2;
    decode_groups(&groups, is_blue, short_year, token)
}

fn decode_groups(
    groups: &[&[Blob]],
    is_blue: bool,
    short_year: bool,
    token: &Cancellation,
) -> Result<Option<(f64, DateRead)>, String> {
    let mut reads = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        let masks: Vec<_> = group.iter().map(|b| b.mask.clone()).collect();
        let counts = if i == 2 {
            vec![if short_year { 2 } else { 4 }]
        } else if masks.len() == 1 {
            vec![1, 2]
        } else {
            vec![2]
        };
        let options: Vec<_> = counts
            .into_iter()
            .flat_map(|count| variants(&masks, count))
            .collect();
        if options.is_empty() {
            return Ok(None);
        }
        let crops: Vec<_> = options
            .iter()
            .flat_map(|(parts, _)| parts.iter().cloned())
            .collect();
        let probabilities = infer(&crops, token)?;
        let mut offset = 0;
        let mut best: HashMap<u32, Reading> = HashMap::new();
        for (parts, penalty) in &options {
            let p = &probabilities[offset..offset + parts.len()];
            offset += parts.len();
            let year_range = if short_year { (0, 99) } else { (1900, 2199) };
            let (low, high) = [(1, 31), (1, 12), year_range][i];
            for mut read in values(p, low, high, *penalty) {
                if i == 2 && short_year {
                    read.number += 2000;
                }
                if best
                    .get(&read.number)
                    .is_none_or(|old| read.score > old.score)
                {
                    best.insert(read.number, read);
                }
            }
        }
        let mut group_reads: Vec<_> = best.into_values().collect();
        group_reads.sort_by(|a, b| b.score.total_cmp(&a.score));
        group_reads.truncate(4);
        reads.push(group_reads);
    }
    let mut dates = Vec::new();
    for d in &reads[0] {
        for m in &reads[1] {
            for y in &reads[2] {
                if chrono::NaiveDate::from_ymd_opt(y.number as i32, m.number, d.number).is_none() {
                    continue;
                }
                let p: Vec<f32> = d
                    .probabilities
                    .iter()
                    .chain(&m.probabilities)
                    .chain(&y.probabilities)
                    .copied()
                    .collect();
                let confidence =
                    (p.iter().map(|v| v.max(1e-8).ln()).sum::<f32>() / p.len() as f32).exp();
                let min = p.iter().copied().fold(1f32, f32::min);
                if confidence < 0.5 || min < 0.03 {
                    continue;
                }
                dates.push((
                    d.score + m.score + y.score,
                    min,
                    DateRead {
                        date: format!("{:02}{:02}{:04}", d.number, m.number, y.number),
                        confidence,
                        requires_review: short_year || !is_blue || confidence < 0.85 || min < 0.4,
                    },
                ));
            }
        }
    }
    dates.sort_by(|a, b| b.0.total_cmp(&a.0));
    if dates.len() > 1 && dates[0].0 - dates[1].0 < 1.0 {
        dates[0].2.requires_review = true;
    }
    Ok(dates
        .into_iter()
        .next()
        .map(|(score, _, date)| (score, date)))
}

fn consensus(primary: Option<DateRead>, alternatives: Vec<DateRead>) -> Option<DateRead> {
    let first = primary.as_ref().or(alternatives.first())?;
    if alternatives.len() < 2 || alternatives.iter().any(|v| v.date != first.date) {
        return primary;
    }
    if primary.is_some() {
        // Short years and ambiguous splits never pass the regular decoder's checks.
        return alternatives
            .into_iter()
            .filter(|v| !v.requires_review)
            .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
            .or(primary);
    }
    let mut fallback = alternatives
        .into_iter()
        .min_by(|a, b| a.confidence.total_cmp(&b.confidence))?;
    fallback.requires_review = true;
    Some(fallback)
}

// JPEG chroma bleed can connect adjacent digits even when the classifier is
// confident. Check darker ink independently of the blue-channel thresholds.
fn reconcile_ink(mut primary: Option<DateRead>, readings: &[DateRead]) -> Option<DateRead> {
    let strong = readings
        .iter()
        .filter(|r| !r.requires_review)
        .collect::<Vec<_>>();
    let best = strong
        .iter()
        .copied()
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence));
    if let Some(candidate) = best {
        let support = readings.iter().filter(|r| r.date == candidate.date).count();
        let replacing_strong = primary.as_ref().is_some_and(|d| !d.requires_review);
        if primary.as_ref().is_none_or(|d| d.date != candidate.date)
            && support >= 2
            && (!replacing_strong || strong.len() >= 2)
            && strong.iter().all(|r| r.date == candidate.date)
        {
            // The two methods disagree, or there was no original reading.
            // Show the corroborated alternative, but never preselect it.
            let mut proposed = candidate.clone();
            proposed.requires_review = true;
            return Some(proposed);
        }
    }
    if let Some(d) = &mut primary {
        if readings
            .iter()
            .any(|r| r.date != d.date && !r.requires_review)
            || readings.iter().filter(|r| r.date != d.date).count() >= 2
        {
            d.requires_review = true;
        }
    }
    primary
}

fn check_ink(
    image: &RgbImage,
    primary: Option<DateRead>,
    token: &Cancellation,
) -> Result<Option<DateRead>, String> {
    let mut checks = Vec::new();
    for level in [215, 225, 190, 205, 235] {
        token.check()?;
        let Some((mask, true)) = ink_mask(image, 4, 2, Some(level)) else {
            continue;
        };
        if let Some((_, d)) = decode(&components(&mask), true, token)? {
            if checks.is_empty()
                && primary
                    .as_ref()
                    .is_some_and(|p| p.date == d.date && !p.requires_review && !d.requires_review)
            {
                return Ok(primary);
            }
            checks.push(d);
        }
    }
    Ok(reconcile_ink(primary, &checks))
}

pub fn read(image: &RgbImage, token: &Cancellation) -> Result<Option<DateRead>, String> {
    token.check()?;
    let Some((mask, is_blue)) = pen_mask(image, 12) else {
        return mono_date::read(image, token);
    };
    if !is_blue {
        let (date, ruled) = mono_date::read_form(image, token)?;
        if ruled || date.is_some() {
            return Ok(date);
        }
    }
    let blobs = components(&mask);
    if is_blue {
        let primary = decode(&blobs, true, token)?.map(|(_, value)| value);
        if image.width() > 1400 || image.height() > 240 {
            return Ok(primary);
        }
        if primary.as_ref().is_some_and(|d| !d.requires_review) {
            return check_ink(image, primary, token);
        }
        // Only retry a small uncertain crop. A stronger reading must pass
        // the original per-digit checks and agree with all other readings.
        let mut alternatives = Vec::new();
        let levels = if primary.is_some() {
            &[10, 11, 13, 14][..]
        } else {
            &[14, 16, 20][..]
        };
        for &delta in levels {
            token.check()?;
            let Some((retry, true)) = pen_mask(image, delta) else {
                continue;
            };
            if let Some((_, value)) = decode(&components(&retry), true, token)? {
                alternatives.push(value);
            }
        }
        // A blue pen can have stronger separation from green than from red.
        // Re-read only uncertain crops. Never count a weak vote as a strong one.
        if alternatives.iter().all(|d| d.requires_review) {
            let mut extra = Vec::new();
            for level in [6, 8, 10, 12] {
                token.check()?;
                let Some((retry, true)) = pen_channels(image, 3, level) else {
                    continue;
                };
                if let Some((_, value)) = decode(&components(&retry), true, token)? {
                    extra.push(value);
                }
            }
            if extra.iter().filter(|d| !d.requires_review).count() >= 2 {
                alternatives.extend(extra);
            }
        }
        let checked = check_ink(image, consensus(primary, alternatives), token)?;
        if checked
            .as_ref()
            .is_none_or(|d| d.requires_review && d.confidence < 0.80)
        {
            if let Some(date) = mono_date::read(image, token)? {
                return Ok(Some(date));
            }
        }
        return Ok(checked);
    }
    // With black ink, printed labels can precede the date. Evaluate suffixes;
    // uncertain readings remain visible for review, never silently corrected.
    let mut best = None;
    for start in 0..blobs.len().saturating_sub(5) {
        token.check()?;
        if let Some(candidate) = decode(&blobs[start..], false, token)? {
            if best.as_ref().is_none_or(|(score, _)| candidate.0 > *score) {
                best = Some(candidate);
            }
        }
    }
    Ok(best.map(|(_, d)| d))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disagreement_never_auto_selects_a_date() {
        let read = |date: &str, review| DateRead {
            date: date.into(),
            requires_review: review,
            confidence: 0.93,
        };
        let first = read("15052021", false);
        let other = read("15052027", false);
        let single = reconcile_ink(Some(first.clone()), std::slice::from_ref(&other)).unwrap();
        assert!(single.requires_review);
        assert_eq!(single.date, first.date);
        let double = reconcile_ink(Some(first.clone()), &[other.clone(), other.clone()]).unwrap();
        assert!(double.requires_review);
        assert_eq!(double.date, other.date);
        assert!(reconcile_ink(None, std::slice::from_ref(&other)).is_none());
        assert!(
            reconcile_ink(Some(read("15052021", true)), std::slice::from_ref(&first))
                .unwrap()
                .requires_review
        );
        assert!(
            !reconcile_ink(Some(first.clone()), &[first])
                .unwrap()
                .requires_review
        );
    }

    #[test]
    fn synthetic_pen_dates_use_the_packaged_digit_model() {
        // Two generated blue stroke samples. No real records or external services.
        for expected in ["01122026", "28112026"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("tests/fixtures/pen-{expected}.png"));
            let image = image::open(path).unwrap().to_rgb8();
            let value = read(&image, &Cancellation::default()).unwrap().unwrap();
            assert_eq!(value.date, expected);
            let (mask, blue) = pen_mask(&image, 12).unwrap();
            let mut blobs = components(&mask);
            assert_eq!(blobs.len(), 10);
            blobs.drain(6..8);
            let (_, short) = decode(&blobs, blue, &Cancellation::default())
                .unwrap()
                .unwrap();
            assert_eq!(short.date, expected);
            assert!(short.requires_review);
        }
    }

    #[test]
    fn uncertain_date_needs_concordant_ink_and_a_strong_read() {
        let weak = DateRead {
            date: "01022026".into(),
            confidence: 0.8,
            requires_review: true,
        };
        let strong = DateRead {
            confidence: 0.92,
            requires_review: false,
            ..weak.clone()
        };
        let other = DateRead {
            date: "07022026".into(),
            ..strong.clone()
        };
        assert!(
            !consensus(Some(weak.clone()), vec![weak.clone(), strong.clone()])
                .unwrap()
                .requires_review
        );
        assert!(
            consensus(Some(weak.clone()), vec![strong.clone(), other.clone()])
                .unwrap()
                .requires_review
        );
        assert!(
            consensus(Some(weak.clone()), vec![weak.clone(), weak.clone()])
                .unwrap()
                .requires_review
        );
        assert!(
            consensus(None, vec![strong.clone(), strong.clone()])
                .unwrap()
                .requires_review
        );
        assert!(consensus(None, vec![strong, other]).is_none());
    }

    #[test]
    fn empty_and_cancelled_date_images_never_load_the_model() {
        let image = RgbImage::from_pixel(100, 40, image::Rgb([255, 255, 255]));
        assert!(read(&image, &Cancellation::default()).unwrap().is_none());
        let token = Cancellation::default();
        token.cancel();
        assert!(read(&image, &token).is_err());
    }
    #[test]
    #[ignore = "Requires TENTAMUS_DATE_DIR with extracted test date crops"]
    fn short_year_on_handwriting_requires_review() {
        let dir = std::path::PathBuf::from(std::env::var("TENTAMUS_DATE_DIR").unwrap());
        for index in [0, 3] {
            let img = image::open(dir.join(format!("native-date-{index}.png")))
                .unwrap()
                .to_rgb8();
            let (mask, blue) = pen_mask(&img, 12).unwrap();
            let mut blobs = components(&mask);
            let original = decode(&blobs, blue, &Default::default())
                .unwrap()
                .unwrap()
                .1;
            assert_eq!(blobs.len(), 10);
            // Remove the two century digits while retaining both separators.
            blobs.drain(6..8);
            let short = decode(&blobs, blue, &Default::default())
                .unwrap()
                .unwrap()
                .1;
            assert_eq!(short.date, original.date);
            assert!(short.requires_review);
        }
    }

    #[test]
    fn date_years_are_read_from_digits_without_a_fixed_sample_year() {
        for year in [1998, 2001, 2026, 2037, 2112] {
            let p: Vec<[f32; 10]> = year
                .to_string()
                .bytes()
                .map(|c| {
                    let mut p = [0.001; 10];
                    p[(c - b'0') as usize] = 0.991;
                    p
                })
                .collect();
            assert_eq!(values(&p, 1900, 2199, 0.)[0].number, year);
        }
    }
}
