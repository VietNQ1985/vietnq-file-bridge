//! Monochrome scan cleanup for a single date line already located by the header OCR.
use super::{components, decode_groups, Blob, Cancellation, DateRead, Mask, RgbImage};

fn intensity(p: &image::Rgb<u8>) -> u8 {
    ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29 + 128) >> 8) as u8
}

struct Row {
    ruled: bool,
    width: usize,
    height: usize,
    gray: Vec<u8>,
    dark: u8,
    paper: u8,
}

fn align(image: &RgbImage) -> Option<Row> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if !(80..=1400).contains(&w) || !(42..=240).contains(&h) {
        return None;
    }
    let gray = image.pixels().map(intensity).collect::<Vec<_>>();
    let mut hist = [0usize; 256];
    for &v in &gray {
        hist[v as usize] += 1;
    }
    let q = |pct| {
        let mut sum = 0;
        hist.iter()
            .position(|&n| {
                sum += n;
                sum * 100 >= w * h * pct
            })
            .unwrap_or(255) as u8
    };
    let dark = q(2);
    let paper = q(90);
    if paper.saturating_sub(dark) < 48 {
        return None;
    }
    // Vote for a long rule above the handwriting. Tilt is the end-to-end
    // difference in pixels. A short text stroke cannot align the whole row.
    let cutoff = dark + (paper - dark) / 2;
    let center = w as i32 / 2;
    let max = (w as i32 / 20).min(h as i32 / 3);
    let mut best = (0usize, 0i32, 0i32);
    let mut dots = vec![];
    for y in 0..h * 48 / 100 {
        for x in (0..w).step_by(2) {
            if gray[y * w + x] < cutoff {
                dots.push((x as i32 - center, y as i32));
            }
        }
    }
    let mut votes = vec![0usize; h];
    for slope in -max..=max {
        votes.fill(0);
        for &(x, y) in &dots {
            let y = y - (x * slope + center).div_euclid(w as i32);
            if let Some(v) = votes.get_mut(y as usize) {
                *v += 1;
            }
        }
        for y in 1..h * 4 / 10 {
            let total = votes[y - 1] + votes[y] + votes[y + 1];
            if total > best.0 {
                best = (total, y as i32, slope);
            }
        }
    }
    let ruled = best.0 * 100 >= w * 24;
    let (top, slope) = if ruled {
        ((best.1 + 4) as usize, best.2)
    } else {
        (h / 9, 0)
    };
    let bottom = h * 79 / 100;
    let height = bottom.checked_sub(top)?;
    let mut row = vec![255; w * height];
    for x in 0..w {
        let offset = ((x as i32 - center) * slope + center).div_euclid(w as i32);
        for y in 0..height {
            let sy = (y + top) as i32 + offset;
            if sy >= 0 && (sy as usize) < h {
                row[y * w + x] = gray[sy as usize * w + x];
            }
        }
    }
    Some(Row {
        ruled,
        width: w,
        height,
        gray: row,
        dark,
        paper,
    })
}

fn strokes(row: &Row, pct: u16, repair: bool) -> Vec<Blob> {
    let (w, h) = (row.width, row.height);
    let level = row.dark as u16 + (row.paper - row.dark) as u16 * pct / 100;
    let mask = Mask {
        w,
        h,
        pixels: row
            .gray
            .iter()
            .map(|&v| if (v as u16) <= level { 255 } else { 0 })
            .collect(),
    };
    let mut blobs = components(&mask);
    blobs.retain(|b| b.mask.h * 100 >= h * 34 && b.y * 100 < h * 66);
    // Fractured loops produce separate vertical components whose horizontal spans overlap.
    let mut merged: Vec<Blob> = vec![];
    for b in blobs {
        if let Some(last) = merged.last_mut() {
            if last.x + last.mask.w > b.x + 2 {
                let left = last.x;
                let right = (last.x + last.mask.w).max(b.x + b.mask.w);
                let top = last.y.min(b.y);
                let bot = (last.y + last.mask.h).max(b.y + b.mask.h);
                last.y = top;
                last.mask = mask.crop(left, top, right - left, bot - top);
                continue;
            }
        }
        merged.push(b);
    }
    if !repair {
        return merged;
    }
    let mut edges = vec![0; merged.len() + 1];
    for (i, b) in merged.iter().enumerate() {
        let x0 = if i == 0 {
            0
        } else {
            merged[i - 1].x + merged[i - 1].mask.w
        };
        edges[i] = ((x0 + b.x) / 2).max(b.x.saturating_sub(h / 10));
    }
    if let Some(b) = merged.last() {
        edges[merged.len()] = (b.x + b.mask.w + h / 10).min(w);
    }
    for (i, b) in merged.iter_mut().enumerate() {
        // Only collect fragments near the detected stroke. Keep baseline dots
        // away from glyphs that have no break in the vertical direction.
        if b.mask.h * 100 >= h * 65 || b.mask.w * 100 > b.mask.h * 62 {
            continue;
        }
        let x = edges[i].max(b.x.saturating_sub(h / 14));
        let right = edges[i + 1].min(b.x + b.mask.w + h / 14);
        if right <= x {
            continue;
        }
        let top = b.y.saturating_sub(h / 5);
        let bot = (b.y + b.mask.h + h / 10).min(h);
        let crop = mask.crop(x, top, right - x, bot - top);
        if let Some(m) = crop.tight() {
            b.mask = m;
        }
    }
    merged
}

// Second pass: bridge isolated one-pixel breaks in the same digit only.
fn bridge(mask: &mut Mask) {
    for row in mask.pixels.chunks_exact_mut(mask.w) {
        let mut prev = 0;
        for i in 0..row.len() {
            let old = row[i];
            row[i] = old.max(prev).max(row.get(i + 1).copied().unwrap_or(0));
            prev = old;
        }
    }
}

fn read_level(
    row: &Row,
    pct: u16,
    repair: bool,
    token: &Cancellation,
) -> Result<Option<DateRead>, String> {
    let mut all = strokes(row, pct, repair);
    let Some(last) = all.last() else {
        return Ok(None);
    };
    let joined = last.mask.w * 10 > row.height * 6;
    // Only split the final glyph if there is room for two inked digits.
    let count = if joined { 9 } else { 10 };
    if all.len() < count || (repair && joined) {
        return Ok(None);
    }
    let offset = all.len() - count;
    let group = &mut all[offset..];
    // Full DD/MM/YYYY needs two tall slashes. The date must form a single
    // run; never take a digit from the printed label or the next field.
    if [2, 5].iter().any(|&i| {
        let s = &group[i];
        s.mask.h * 100 < row.height * 56
            || s.mask.w * 100 > s.mask.h * 46
            || s.y * 100 > row.height * 32
    }) || group
        .windows(2)
        .any(|pair| pair[1].x.saturating_sub(pair[0].x + pair[0].mask.w) > row.height * 3 / 5)
        || group.last().unwrap().x - group[0].x < row.height * 2
    {
        return Ok(None);
    }
    if repair {
        for blob in &mut *group {
            bridge(&mut blob.mask);
        }
    }
    let groups = [&group[..2], &group[3..5], &group[6..]];
    // Keep the classifier's uncertainty flag until consensus has been
    // evaluated; the final monochrome result always requires review.
    Ok(decode_groups(&groups, true, false, token)?.map(|(_, d)| d))
}

fn agreed(votes: &[(u16, DateRead)]) -> Option<DateRead> {
    let mut ranked = Vec::new();
    for (_, value) in votes {
        if ranked
            .iter()
            .any(|(_, _, r): &(usize, usize, &DateRead)| r.date == value.date)
        {
            continue;
        }
        let mut levels = Vec::new();
        let mut strong = 0;
        let mut best = value;
        for (level, d) in votes.iter().filter(|(_, d)| d.date == value.date) {
            if !levels.contains(level) {
                levels.push(*level);
            }
            if !d.requires_review {
                strong += 1;
            }
            if d.confidence > best.confidence {
                best = d;
            }
        }
        ranked.push((levels.len(), strong, best));
    }
    ranked.sort_by_key(|&(n, strong, _)| std::cmp::Reverse((n, strong)));
    let &(n, strong, best) = ranked.first()?;
    if n < 2
        || (strong == 0 && (n < 3 || best.confidence < 0.76))
        || ranked
            .iter()
            .skip(1)
            .any(|&(count, confident, _)| count >= n || confident > 0)
    {
        return None;
    }
    let mut result = best.clone();
    result.requires_review = true;
    Some(result)
}

pub(super) fn read(image: &RgbImage, token: &Cancellation) -> Result<Option<DateRead>, String> {
    Ok(read_form(image, token)?.0)
}

// The unstructured reader can handle loose short dates. Once a form row
// has been found, retrying arbitrary suffixes may override a rejection.
pub(super) fn read_form(
    image: &RgbImage,
    token: &Cancellation,
) -> Result<(Option<DateRead>, bool), String> {
    token.check()?;
    let Some(row) = align(image) else {
        return Ok((None, false));
    };
    let result = read_row(&row, token)?;
    Ok((result, row.ruled))
}

fn read_row(row: &Row, token: &Cancellation) -> Result<Option<DateRead>, String> {
    // On a genuinely two-tone input every threshold produces the same
    // pixels. Require separate raw and repaired reads instead of counting
    // repeated copies of one mask as independent evidence.
    if row.gray.iter().all(|&v| v <= row.dark || v >= row.paper) {
        let mut picked = Vec::new();
        for repair in [false, true] {
            token.check()?;
            if let Some(d) = read_level(row, 64, repair, token)? {
                if d.confidence >= 0.75 {
                    picked.push((u16::from(repair), d));
                }
            }
        }
        return Ok(agreed(&picked));
    }
    let mut votes = Vec::new();
    for level in [64, 80, 76, 84, 87, 60, 89, 72] {
        for repair in [false, true] {
            token.check()?;
            if let Some(date) = read_level(row, level, repair, token)? {
                if date.confidence >= 0.75 {
                    let strong = !date.requires_review;
                    votes.push((level, date));
                    // Keep the original stroke if every digit was clear.
                    if strong {
                        break;
                    }
                }
            }
        }
        if votes.len() >= 3
            && votes
                .iter()
                .all(|(_, d)| !d.requires_review && d.date == votes[0].1.date)
            && votes.iter().any(|(level, _)| *level != votes[0].0)
        {
            break;
        }
    }
    Ok(agreed(&votes))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn value(date: &str, weak: bool) -> DateRead {
        DateRead {
            date: date.into(),
            confidence: 0.92,
            requires_review: weak,
        }
    }
    #[test]
    fn votes_require_distinct_settings_and_no_strong_conflict() {
        let normal = value("07112029", false);
        let other = value("07112019", false);
        assert!(agreed(&[(64, normal.clone()), (64, normal.clone())]).is_none());
        assert!(agreed(&[(64, normal.clone()), (72, normal.clone()), (80, other)]).is_none());
        let win = agreed(&[(64, normal.clone()), (72, normal.clone())]).unwrap();
        assert_eq!(win.date, normal.date);
        assert!(win.requires_review);
        assert!(agreed(&[(64, value("12072023", true)), (76, value("12072023", true))]).is_none());
    }
    #[test]
    fn no_date_from_ruling_only_or_cancelled_job() {
        let mut img = RgbImage::from_pixel(560, 120, image::Rgb([250; 3]));
        for x in 0..img.width() {
            img.put_pixel(x, 18 + x / 50, image::Rgb([15; 3]));
            if x % 10 < 5 {
                for y in 89..94 {
                    img.put_pixel(x, y, image::Rgb([10; 3]));
                }
            }
        }
        let token = Cancellation::default();
        assert!(read(&img, &token).unwrap().is_none());
        token.cancel();
        assert!(read(&img, &token).is_err());
    }
    #[test]
    fn black_digits_under_a_tilted_rule_remain_suggestions() {
        for date in ["01122026", "28112026"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("tests/fixtures/pen-{date}.png"));
            let source = image::open(path).unwrap().to_luma8();
            let mut img = RgbImage::from_pixel(source.width() + 40, 110, image::Rgb([255; 3]));
            for x in 0..img.width() {
                let delta = x / 60;
                for y in 8..11 {
                    img.put_pixel(x, y + delta, image::Rgb([0; 3]));
                }
                if x < source.width() {
                    for y in 0..source.height() {
                        if source.get_pixel(x, y)[0] < 155 {
                            img.put_pixel(x, y + 9 + delta, image::Rgb([0; 3]));
                        }
                    }
                }
            }
            let v = read(&img, &Default::default()).unwrap().unwrap();
            assert_eq!(v.date, date);
            assert!(v.requires_review);
        }
    }

    #[test]
    fn ruled_form_does_not_retry_invalid_dates_as_shorter_suffixes() {
        let token = Cancellation::default();
        let mut digits = std::collections::HashMap::new();
        for sequence in ["01122026", "28112026"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("tests/fixtures/pen-{sequence}.png"));
            let source = image::open(path).unwrap().to_rgb8();
            let (mask, _) = super::super::pen_mask(&source, 12).unwrap();
            let text = format!("{}/{}/{}", &sequence[..2], &sequence[2..4], &sequence[4..]);
            for (ch, b) in text.chars().zip(components(&mask)) {
                digits.insert(ch, b.mask);
            }
        }
        for (text, expected) in [
            ("18/10/2028", Some("18102028")),
            ("00/12/2026", None),
            ("88/01/2026", None),
            ("12/18/2020", None),
        ] {
            let mut img = RgbImage::from_pixel(480, 122, image::Rgb([255; 3]));
            for x in 0..480 {
                for y in 16..19 {
                    img.put_pixel(x, y, image::Rgb([0; 3]));
                }
                if x % 11 < 4 {
                    for y in 86..90 {
                        img.put_pixel(x, y, image::Rgb([15; 3]));
                    }
                }
            }
            for (n, ch) in text.chars().enumerate() {
                let glyph = &digits[&ch];
                for (idx, &value) in glyph.pixels.iter().enumerate() {
                    if value != 0 {
                        let x = 16 + n * 44 + idx % glyph.w;
                        let y = 83 - glyph.h + idx / glyph.w;
                        img.put_pixel(x as u32, y as u32, image::Rgb([0; 3]));
                    }
                }
            }
            let actual = super::super::read(&img, &token).unwrap();
            assert_eq!(actual.as_ref().map(|v| v.date.as_str()), expected);
            assert!(actual.is_none_or(|d| d.requires_review));
        }
    }
}
