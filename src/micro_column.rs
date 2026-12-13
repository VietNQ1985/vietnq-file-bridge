//! Read only the first table column. The header alone cannot contain the row IDs.
use crate::{native_pdf, scan_task::Cancellation};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{Rgb, RgbImage};

#[derive(Default, Clone)]
pub(super) struct SampleColumn {
    pub printed: Vec<String>,
    pub pen: Vec<PenSample>,
}

#[derive(Clone, Copy)]
struct Edge {
    x: i32,
    slope: i32,
}

impl Edge {
    fn at(self, y: i32) -> i32 {
        self.x + (y * self.slope + 500).div_euclid(1000)
    }
}

// Estimate skew by voting for long rules through the middle of the page.
// A text stroke or a short heading box must not be mistaken for a rule.
fn edges(img: &RgbImage) -> Option<(Edge, Edge)> {
    let (w, h) = img.dimensions();
    let mid = h as i32 / 2;
    let limit = (w * 36 / 100) as i32;
    let mut dots = Vec::new();
    let mut rows = 0;
    for y in (h * 22 / 100..h * 75 / 100).step_by(4) {
        rows += 1;
        for x in w / 50..limit as u32 {
            if img.get_pixel(x, y)[2] < 165 {
                dots.push((x as i32, y as i32 - mid));
            }
        }
    }
    if rows < 20 || dots.len() > rows * limit as usize / 3 {
        return None;
    }
    let mut peaks = Vec::new();
    for slope in (-45..=45).step_by(3) {
        let mut votes = vec![0usize; limit as usize];
        for &(x, dy) in &dots {
            let center = x - Edge { x: 0, slope }.at(dy);
            if let Some(cell) = votes.get_mut(center as usize) {
                *cell += 1;
            }
        }
        for (x, count) in votes.into_iter().enumerate() {
            if count * 100 >= rows * 48 {
                peaks.push((count, Edge { x: x as i32, slope }));
            }
        }
    }
    peaks.sort_by_key(|v| std::cmp::Reverse(v.0));
    let mut borders: Vec<Edge> = Vec::new();
    for (_, edge) in peaks {
        if borders.iter().all(|b| (b.x - edge.x).abs() > 10) {
            borders.push(edge);
        }
    }
    borders.sort_by_key(|e| e.x);
    let [a, b, ..] = borders.as_slice() else {
        return None;
    };
    let ratio = (b.x - a.x) as f32 / w as f32;
    (a.x < w as i32 / 6 && (0.065..0.25).contains(&ratio) && (a.slope - b.slope).abs() <= 9)
        .then_some((*a, *b))
}

fn column_image(img: &RgbImage) -> Option<RgbImage> {
    let (a, b) = edges(img)?;
    let width = (b.x - a.x) as u32;
    let height = img.height() * 56 / 100;
    let top = img.height() * 24 / 100;
    let mid = img.height() as i32 / 2;
    let mut stripe = RgbImage::from_pixel(width, height, Rgb([255; 3]));
    for y in 0..height {
        let left = a.at((top + y) as i32 - mid);
        for x in 0..width {
            let sy = (top + y) as i32 - a.slope * (x as i32 - width as i32 / 2) / 1000;
            if let Some(p) = img.get_pixel_checked((left + x as i32) as u32, sy as u32) {
                stripe.put_pixel(x, y, *p);
            }
        }
    }
    Some(stripe)
}

fn bands(rows: &[usize], threshold: usize, gap: usize) -> Vec<(usize, usize)> {
    let mut result: Vec<(usize, usize)> = Vec::new();
    for (i, &count) in rows.iter().enumerate() {
        if count < threshold {
            continue;
        }
        if let Some(prev) = result.last_mut().filter(|r| i <= r.1 + gap) {
            prev.1 = i + 1;
        } else {
            result.push((i, i + 1));
        }
    }
    result
}

fn code(text: &str) -> Option<String> {
    let s = text.trim().replace(['–', '—', '−'], "-");
    let (prefix, suffix) = s.split_once('-')?;
    let (prefix, suffix) = (prefix.trim(), suffix.trim());
    if prefix.len() == 2
        && suffix.len() == 6
        && prefix
            .bytes()
            .chain(suffix.bytes())
            .all(|c| c.is_ascii_digit())
    {
        Some(format!("{prefix}-{suffix}"))
    } else {
        None
    }
}

// Handwritten IDs are for review only. Each proposal comes from this row,
// never from the filename, today's date or another document.
#[derive(Clone, serde::Serialize)]
pub(crate) struct PenSample {
    pub suggestion: String,
    pub preview: String,
}

fn split_digits(
    mask: &image::GrayImage,
    left: usize,
    right: usize,
    count: usize,
) -> Option<Vec<image::GrayImage>> {
    let cols: Vec<usize> = (left..right)
        .map(|x| {
            (0..mask.height())
                .filter(|&y| mask.get_pixel(x as u32, y)[0] != 0)
                .count()
        })
        .collect();
    let lo = cols.iter().position(|&v| v >= 4)?;
    let hi = cols.iter().rposition(|&v| v >= 4)? + 1;
    if hi - lo < count * 4 || hi - lo > count * mask.height() as usize {
        return None;
    }
    let pitch = (hi - lo) as f32 / count as f32;
    let mut boundaries = vec![lo];
    for index in 1..count {
        let center = lo as f32 + pitch * index as f32;
        let cut = ((center - 0.36 * pitch).ceil() as usize..=(center + 0.36 * pitch) as usize)
            .min_by_key(|&x| {
                // Prefer a valley in the ink, but avoid narrow slivers of a glyph.
                let offset = (x as f32 - center) / pitch;
                (400. * offset * offset) as usize + 25 * (cols[x] + cols[x - 1])
            })?;
        boundaries.push(cut);
    }
    boundaries.push(hi);
    boundaries
        .windows(2)
        .map(|ends| {
            let width = ends[1].checked_sub(ends[0])?;
            let crop = image::imageops::crop_imm(
                mask,
                (left + ends[0]) as u32,
                0,
                width as u32,
                mask.height(),
            )
            .to_image();
            (width >= 3 && crop.as_raw().iter().filter(|&&p| p != 0).count() >= 12).then_some(crop)
        })
        .collect()
}

fn pen_digits(crop: &RgbImage, delta: u8) -> Option<Vec<image::GrayImage>> {
    let (w, h) = crop.dimensions();
    let mask = image::GrayImage::from_fn(w, h, |x, y| {
        let [r, g, b] = crop.get_pixel(x, y).0;
        image::Luma([
            if b.saturating_sub(r) > delta && b.saturating_sub(g) > 3 && r < 245 {
                255
            } else {
                0
            },
        ])
    });
    let mut counts = vec![0usize; w as usize];
    let mut thin = vec![0; w as usize];
    for x in 0..w {
        let mut ys = (0..h).filter(|&y| mask.get_pixel(x, y)[0] > 0);
        let first = ys.next();
        let mut last = first;
        let mut count = usize::from(first.is_some());
        for y in ys {
            last = Some(y);
            count += 1;
        }
        counts[x as usize] = count;
        if first
            .zip(last)
            .is_none_or(|(a, b)| (b - a + 1) * 100 < h * 23)
        {
            thin[x as usize] = 1;
        }
    }
    let a = counts.iter().position(|&v| v >= 4)?;
    let b = counts.iter().rposition(|&v| v >= 4)? + 1;
    let from = a + (b - a) * 13 / 100;
    let to = a + (b - a) * 33 / 100;
    // A visible separator is required before trying the NN-NNNNNN format.
    let (s, e) = bands(&thin[from..to], 1, 0)
        .into_iter()
        .map(|(s, e)| (s + from, e + from))
        .filter(|&(s, e)| counts[s..e].iter().sum::<usize>() >= 6 && (e - s) * 10 >= h as usize)
        .max_by_key(|&(s, e)| e - s)?;
    let mut digits = split_digits(&mask, 0, s, 2)?;
    digits.extend(split_digits(&mask, e, w as usize, 6)?);
    Some(digits)
}

// A faint closing stroke can vanish at every stronger contrast. If two
// different digits still have support, keep that position for review.
fn agreed_digit(votes: &[usize; 10]) -> Option<usize> {
    let n = votes.iter().position(|&v| v >= 2)?;
    (votes.iter().sum::<usize>() == votes[n]).then_some(n)
}

fn read_pen(crop: &RgbImage, token: &Cancellation) -> Result<String, String> {
    let mut digits = Vec::new();
    for delta in [4, 6, 8, 10] {
        if let Some(glyphs) = pen_digits(crop, delta) {
            digits.extend(glyphs);
        }
    }
    if digits.len() < 16 {
        return Ok(String::new());
    }
    let probabilities = crate::handwritten_date::digit_scores(digits, token)?;
    let mut text = String::new();
    for pos in 0..8 {
        if pos == 2 {
            text.push('-');
        }
        let mut votes = [0usize; 10];
        for scores in probabilities.iter().skip(pos).step_by(8) {
            if let Some((n, &p)) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) {
                if p >= 0.50 {
                    votes[n] += 1;
                }
            }
        }
        let accepted = agreed_digit(&votes);
        text.push(accepted.map_or('?', |i| (b'0' + i as u8) as char));
    }
    Ok(text)
}

fn review_prefix(text: &mut String, printed: &[String], lines: &[String]) {
    // A prefix shared by nearby printed codes is only a consistency check.
    // To recover a disputed digit require two full, matching reads of this
    // same line, with the entire suffix independently decoded by the CNN.
    let Some(prefix) = printed.first().and_then(|s| s.get(..2)) else {
        return;
    };
    if text.len() != 9
        || !text.is_ascii()
        || printed.len() < 2
        || !printed.iter().all(|v| v.starts_with(prefix))
    {
        return;
    }
    if let Some(line) = lines.first() {
        if lines.len() >= 2
            && lines.iter().all(|l| l == line)
            && line.starts_with(prefix)
            && line.get(2..) == text.get(2..)
        {
            text.clone_from(line);
            return;
        }
    }
    for (i, expected) in prefix.bytes().enumerate() {
        if text.as_bytes()[i] != expected {
            text.replace_range(i..i + 1, "?");
        }
    }
}

fn line_votes(crop: &RgbImage, token: &Cancellation) -> Result<Vec<String>, String> {
    let mut votes = Vec::new();
    for margin in [3, 5, 7] {
        if crop.width() <= 2 * margin {
            continue;
        }
        let line =
            image::imageops::crop_imm(crop, margin, 0, crop.width() - 2 * margin, crop.height())
                .to_image();
        let Ok(output) = super::recognize_line(&line, token) else {
            token.check()?;
            continue;
        };
        if let Some(row) = output.lines.first() {
            if row.score >= 0.85 {
                if let Some(value) = code(&row.text) {
                    votes.push(value);
                }
            }
        }
    }
    Ok(votes)
}

// In a monochrome scan both ink and print are black. Compare the writing
// with its own ruled cell before treating any high OCR score as printed.
fn mono_rows(stripe: &RgbImage) -> Vec<(usize, usize)> {
    if stripe.width() < 32
        || stripe
            .pixels()
            .any(|p| p[0].abs_diff(p[2]) > 4 || p[1].abs_diff(p[2]) > 4)
    {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let (w, h) = (stripe.width() as usize, stripe.height() as usize);
    let mut grid = vec![false; h];
    for (y, row) in stripe.rows().enumerate() {
        let black = row.filter(|p| p[1] < 167).count();
        if black * 2 > w {
            grid[y] = true;
        }
    }
    let rules: Vec<usize> = bands(
        &grid.iter().map(|&g| usize::from(g)).collect::<Vec<_>>(),
        1,
        3,
    )
    .iter()
    .map(|&(a, b)| (a + b) / 2)
    .collect();
    for edges in rules.windows(2) {
        let a = edges[0];
        let b = edges[1];
        let cell = b - a;
        if !(21..=82).contains(&cell) {
            continue;
        }
        let mut xs = vec![0usize; w];
        let mut ys = vec![0usize; cell];
        for y in a + 3..b - 1 {
            for x in 3..w - 3 {
                if stripe.get_pixel(x as u32, y as u32)[1] < 180 {
                    xs[x] += 1;
                    ys[y - a] += 1;
                }
            }
        }
        let cols = bands(&xs, 3, 0);
        let rows = bands(&ys, 3, 3);
        if !(4..=16).contains(&cols.len()) || rows.is_empty() {
            continue;
        }
        let (l, r) = (cols[0].0, cols.last().unwrap().1);
        let ink = rows.last().unwrap().1 - rows[0].0;
        if ink * 100 < cell * 52
            || (r - l) * 100 < w * 44
            || (r - l) * 10 < ink * 35
            || (r - l) * 10 > ink * 68
        {
            continue;
        }
        candidates.push((a, b));
        if candidates.len() == 32 {
            break;
        }
    }
    candidates
}

fn unanimous(plain: &[String], thresholded: &[String]) -> String {
    let Some(first) = plain.first() else {
        return String::new();
    };
    if plain.len() >= 2
        && thresholded.len() >= 2
        && plain.iter().chain(thresholded).all(|v| v == first)
    {
        first.to_owned()
    } else {
        String::new()
    }
}

fn gray_suggestion(
    stripe: &RgbImage,
    a: usize,
    b: usize,
    token: &Cancellation,
) -> Result<String, String> {
    let w = stripe.width();
    let img = RgbImage::from_fn(w, (b - a + 10) as u32, |x, y| {
        if x < 3 || x + 3 >= w || y < 7 {
            return Rgb([255; 3]);
        }
        let sy = y as usize + a - 5;
        if sy.abs_diff(b) <= 1 || sy >= stripe.height() as usize {
            return Rgb([255; 3]);
        }
        *stripe.get_pixel(x, sy as u32)
    });
    let raw = line_votes(&img, token)?;
    if raw.len() < 2 || !raw.iter().all(|v| v == &raw[0]) {
        return Ok(String::new());
    }
    let solid = RgbImage::from_fn(w, img.height(), |x, y| {
        if img.get_pixel(x, y)[0] < 205 {
            Rgb([0; 3])
        } else {
            Rgb([255; 3])
        }
    });
    Ok(unanimous(&raw, &line_votes(&solid, token)?))
}

fn add_preview(result: &mut SampleColumn, crop: RgbImage, suggestion: String) {
    let mut bytes = std::io::Cursor::new(Vec::new());
    if image::DynamicImage::ImageRgb8(crop)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .is_ok()
    {
        result.pen.push(PenSample {
            suggestion,
            preview: format!(
                "data:image/png;base64,{}",
                STANDARD.encode(bytes.into_inner())
            ),
        });
    }
}

pub(super) fn scan(img: &RgbImage, token: &Cancellation) -> Result<SampleColumn, String> {
    token.check()?;
    let mut result = SampleColumn::default();
    // The table heuristics assume a document scan, not a banner or tiny image.
    if img.width() < 256 || img.height() < 256 || img.width() > 5000 || img.height() > 5000 {
        return Ok(result);
    }
    let Some(stripe) = column_image(img) else {
        return Ok(result);
    };
    let (w, h) = (stripe.width() as usize, stripe.height() as usize);
    let mut black = vec![0usize; h];
    let mut blue = vec![0usize; h];
    let mut grid = vec![false; h];
    for (y, row) in stripe.rows().enumerate() {
        let mut first = w;
        let mut last = 0;
        for (x, pixel) in row.enumerate() {
            let [r, g, b] = pixel.0;
            if b.saturating_sub(r.max(g)) >= 12 && r < 245 {
                blue[y] += 1;
            }
            if x >= 5 && x + 5 < w && b < 163 {
                first = first.min(x);
                last = x;
                black[y] += 1;
            }
        }
        if last.saturating_sub(first) * 10 > w * 8 && black[y] * 4 > w {
            grid[y.saturating_sub(2)..(y + 3).min(h)].fill(true);
        }
    }
    for (i, rule) in grid.iter().enumerate() {
        if *rule {
            black[i] = 0;
        }
    }
    let manual = mono_rows(&stripe);
    for &(start, end) in &manual {
        token.check()?;
        let crop = image::imageops::crop_imm(
            &stripe,
            0,
            start as u32,
            w as u32,
            ((end + 6).min(h) - start) as u32,
        )
        .to_image();
        let suggestion = gray_suggestion(&stripe, start, end, token)?;
        add_preview(&mut result, crop, suggestion);
    }
    for (start, end) in bands(&black, 4, 2).into_iter().take(80) {
        let middle = (start + end) / 2;
        if manual.iter().any(|&(a, b)| (a..b).contains(&middle)) {
            continue;
        }
        token.check()?;
        let height = end - start;
        if !(8..=55).contains(&height) {
            continue;
        }
        let mut xs = vec![0; w];
        for y in start..end {
            for x in 5..w - 5 {
                if stripe.get_pixel(x as u32, y as u32)[2] < 155 {
                    xs[x] += 1;
                }
            }
        }
        let cols = bands(&xs, 2, 1);
        let (Some(first), Some(last)) = (cols.first(), cols.last()) else {
            continue;
        };
        let width = last.1 - first.0;
        if !(4.5..8.5).contains(&(width as f32 / height as f32)) {
            continue;
        }
        let line = RgbImage::from_fn((width + 8) as u32, (height + 6) as u32, |x, y| {
            let sx = first.0 + x as usize - 4;
            let Some(sy) = (start + y as usize).checked_sub(3) else {
                return Rgb([255; 3]);
            };
            if sy >= h || grid[sy] {
                return Rgb([255; 3]);
            }
            Rgb([stripe.get_pixel(sx as u32, sy as u32)[2]; 3])
        });
        let Ok(output) = super::recognize_line(&line, token) else {
            token.check()?;
            continue;
        };
        let Some(row) = output.lines.first() else {
            continue;
        };
        if row.score >= 0.93
            && row
                .text_alignment
                .as_ref()
                .is_some_and(|a| a.tokens.len() >= 9 && a.tokens.iter().all(|t| t.score >= 0.65))
        {
            if let Some(value) = code(&row.text) {
                if !result.printed.contains(&value) {
                    result.printed.push(value);
                }
            }
        }
    }
    for (start, end) in bands(&blue, 5, 5) {
        token.check()?;
        if end - start < 10 || end - start > 70 {
            continue;
        }
        let mut xs = vec![0; w];
        for y in start..end {
            for (x, v) in xs.iter_mut().enumerate() {
                let [r, g, b] = stripe.get_pixel(x as u32, y as u32).0;
                if b.saturating_sub(r.max(g)) >= 12 && r < 245 {
                    *v += 1;
                }
            }
        }
        let spans = bands(&xs, 2, 0);
        if spans.len() >= 4 && spans.last().unwrap().1 - spans[0].0 >= (end - start) * 3 {
            token.check()?;
            let top = start.saturating_sub(6);
            let crop = image::imageops::crop_imm(
                &stripe,
                0,
                top as u32,
                w as u32,
                ((end + 5).min(h) - top) as u32,
            )
            .to_image();
            let mut suggestion = read_pen(&crop, token).unwrap_or_default();
            token.check()?;
            if !suggestion.is_empty()
                && result.printed.len() >= 2
                && result
                    .printed
                    .first()
                    .is_some_and(|v| !suggestion.starts_with(&v[..2]))
            {
                let votes = line_votes(&crop, token)?;
                review_prefix(&mut suggestion, &result.printed, &votes);
            }
            add_preview(&mut result, crop, suggestion);
            if result.pen.len() >= 32 {
                break;
            }
        }
    }

    token.check()?;
    Ok(result)
}

// A unit can occur in the last table column rather than the title.
// Never infer it from the organism or the method.
pub(super) fn repeated_unit(img: &RgbImage, token: &Cancellation) -> Option<&'static str> {
    let (w, h) = img.dimensions();
    let area =
        image::imageops::crop_imm(img, w * 88 / 100, h * 30 / 100, w * 9 / 100, h * 22 / 100)
            .to_image();
    let scaled = image::imageops::resize(
        &area,
        area.width() * 2,
        area.height() * 2,
        image::imageops::FilterType::Triangle,
    );
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(scaled)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .ok()?;
    let text = native_pdf::ocr_cancelled(bytes.get_ref(), "eng", "--psm 6", 200, token).ok()?;
    let mut counts = [0; 2];
    for line in text.lines() {
        match crate::record_templates::normalize_unit(line).as_str() {
            "CFU" => counts[0] += 1,
            "MPN" => counts[1] += 1,
            _ => (),
        }
    }
    match counts {
        [n, 0] if n >= 2 => Some("CFU"),
        [0, n] if n >= 2 => Some("MPN"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_digit_needs_repetition_and_no_disagreement() {
        assert_eq!(agreed_digit(&[0, 0, 0, 2, 0, 0, 0, 0, 0, 0]), Some(3));
        assert_eq!(agreed_digit(&[0, 0, 0, 3, 0, 0, 0, 0, 1, 0]), None);
        assert_eq!(agreed_digit(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 0]), None);
    }
    #[test]
    fn monochrome_handwriting_requires_matching_line_reads() {
        let ok = vec!["31-123456".to_owned(); 2];
        assert_eq!(unanimous(&ok, &ok), "31-123456");
        assert!(unanimous(&ok, &ok[..1]).is_empty());
        let mut mismatch = ok.clone();
        mismatch[0] = "31-023456".to_owned();
        assert!(unanimous(&ok, &mismatch).is_empty());
    }

    #[test]
    fn require_an_entire_code_and_never_repair_ambiguous_digits() {
        assert_eq!(code(" 29 – 123456 ").as_deref(), Some("29-123456"));
        for value in [
            "29-12O456",
            "2026-05-12",
            "29-123456/7",
            "29-1234567",
            "X29-123456",
            "29/123456",
        ] {
            assert!(code(value).is_none());
        }
    }

    #[test]
    fn prefix_context_never_generates_a_code_without_two_independent_line_reads() {
        let printed = vec!["29-123456".to_string(), "29-123457".to_string()];
        let good = "29-654321".to_string();
        for votes in [
            vec![],
            vec![good.clone()],
            vec![good.clone(), "29-654322".into()],
            vec!["29-000000".into(), "29-000000".into()],
        ] {
            let mut value = "79-654321".to_string();
            review_prefix(&mut value, &printed, &votes);
            assert_eq!(value, "?9-654321");
        }
        let mut value = "79-654321".to_string();
        review_prefix(&mut value, &printed, &[good.clone(), good.clone()]);
        assert_eq!(value, good);
    }

    #[test]
    fn blank_images_and_cancelled_jobs_do_not_run_the_model() {
        let token = Cancellation::default();
        for (w, h) in [(1, 1), (710, 930)] {
            let blank = RgbImage::from_pixel(w, h, Rgb([255; 3]));
            let result = scan(&blank, &token).unwrap();
            assert!(result.printed.is_empty() && result.pen.is_empty());
            assert!(pen_digits(&blank, 10).is_none());
        }
        token.cancel();
        assert!(scan(&RgbImage::new(350, 350), &token).is_err());
    }

    #[test]
    fn locate_skewed_rules_and_reject_an_isolated_line() {
        let mut img = RgbImage::from_pixel(800, 1000, Rgb([255; 3]));
        for x in [55, 190] {
            for y in 200..780 {
                img.put_pixel(x + (y * 18 + 500) / 1000, y, Rgb([0; 3]));
            }
            if x == 55 {
                assert!(edges(&img).is_none());
            }
        }
        let (left, right) = edges(&img).unwrap();
        assert_eq!((left.slope, right.slope), (18, 18));
        assert_eq!(right.x - left.x, 135);
    }
}
