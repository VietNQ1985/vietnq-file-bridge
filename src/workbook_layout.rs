//! Read Excel's own print definitions. Never edit the source workbook.
use anyhow::{bail, ensure, Context, Result};
use quick_xml::{events::Event, Reader};
use std::{fs::File, io::Read, path::Path};

#[derive(Default, Debug)]
pub struct Layout {
    pub areas: Vec<(usize, String)>,
    pub active_sheet: usize,
}
pub fn read(path: &Path) -> Result<Layout> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    let entry = zip.by_name("xl/workbook.xml")?;
    ensure!(entry.size() < 8 * 1024 * 1024, "Thông tin workbook quá lớn");
    let mut bytes = Vec::new();
    entry.take(8 * 1024 * 1024).read_to_end(&mut bytes)?;
    parse(&bytes)
}
fn parse(bytes: &[u8]) -> Result<Layout> {
    let mut reader = Reader::from_reader(bytes);
    let mut layout = Layout::default();
    let mut area_sheet = None;
    let mut area = String::new();
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == b"workbookView" => {
                for a in e.attributes() {
                    let a = a?;
                    if a.key.as_ref() == b"activeTab" {
                        layout.active_sheet = a
                            .normalized_value(quick_xml::XmlVersion::default())?
                            .parse()
                            .unwrap_or(0);
                    }
                }
            }
            Event::Start(e) if e.local_name().as_ref() == b"definedName" => {
                let mut name = String::new();
                let mut sheet = None;
                for a in e.attributes() {
                    let a = a?;
                    match a.key.as_ref() {
                        b"name" => {
                            name = a
                                .normalized_value(quick_xml::XmlVersion::default())?
                                .into_owned()
                        }
                        b"localSheetId" => {
                            sheet = a
                                .normalized_value(quick_xml::XmlVersion::default())?
                                .parse()
                                .ok()
                        }
                        _ => {}
                    }
                }
                area_sheet = if name == "_xlnm.Print_Area" {
                    sheet
                } else {
                    None
                };
                area.clear();
            }
            Event::Text(e) if area_sheet.is_some() => area.push_str(&e.decode()?),
            Event::GeneralRef(e) if area_sheet.is_some() => {
                let name = e.decode()?;
                area.push_str(&quick_xml::escape::unescape(&format!("&{name};"))?);
            }
            Event::End(e) if e.local_name().as_ref() == b"definedName" => {
                if let Some(sheet) = area_sheet.take() {
                    layout.areas.push((sheet, area.clone()));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(layout)
}
fn pieces(value: &str, separator: char) -> Result<Vec<String>> {
    let mut quoted = false;
    let mut part = String::new();
    let mut output = Vec::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' {
            part.push(c);
            if quoted && chars.peek() == Some(&'\'') {
                part.push(chars.next().unwrap());
            } else {
                quoted = !quoted;
            }
        } else if c == separator && !quoted {
            output.push(std::mem::take(&mut part));
        } else {
            part.push(c);
        }
    }
    ensure!(!quoted, "Tên sheet trong vùng in chưa đóng dấu nháy");
    output.push(part);
    Ok(output)
}
fn column(value: &str) -> Result<u32> {
    ensure!(
        !value.is_empty() && value.len() <= 3 && value.bytes().all(|c| c.is_ascii_uppercase()),
        "Cột vùng in không hợp lệ"
    );
    Ok(value.bytes().fold(0, |n, c| n * 26 + (c - b'A' + 1) as u32))
}
fn cell(value: &str) -> Result<(u32, u32)> {
    let split = value
        .find(|c: char| c.is_ascii_digit())
        .context("Thiếu số dòng trong vùng in")?;
    let c = column(&value[..split])?;
    let r = value[split..].parse::<u32>()?;
    ensure!(
        r > 0 && r <= 30000 && c <= 200,
        "Vùng in vượt giới hạn 30.000 dòng / 200 cột"
    );
    Ok((r, c))
}
pub fn normalize(value: &str, sheet: &str) -> Result<String> {
    let value = value.trim().trim_start_matches('=');
    ensure!(!value.is_empty(), "Chưa có vùng in");
    let mut areas = Vec::new();
    for raw in pieces(value, ',')? {
        let parts = pieces(raw.trim(), '!')?;
        ensure!(parts.len() <= 2, "Vùng in không hợp lệ");
        if parts.len() == 2 {
            let name = parts[0].trim().trim_matches('\'').replace("''", "'");
            ensure!(
                !name.contains(['[', ']']) && name.eq_ignore_ascii_case(sheet),
                "Vùng in tham chiếu sheet khác hoặc workbook ngoài"
            );
        }
        let range = parts.last().unwrap().trim().replace('$', "").to_uppercase();
        let ends = range.split(':').collect::<Vec<_>>();
        ensure!(ends.len() <= 2, "Vùng in không hợp lệ");
        let first = cell(ends[0])?;
        let last = cell(ends.last().unwrap())?;
        ensure!(
            first.0 <= last.0 && first.1 <= last.1,
            "Vùng in bị đảo đầu và cuối"
        );
        let normalized = if ends.len() == 1 {
            format!("{range}:{range}")
        } else {
            range
        };
        if !areas.contains(&normalized) {
            areas.push(normalized);
        }
    }
    if areas.is_empty() || areas.len() > 16 {
        bail!("Vùng in phải có từ 1 đến 16 khu vực hữu hạn");
    }
    Ok(areas.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn print_areas_use_local_sheet_ids_and_preserve_disjoint_ranges() {
        let xml=br#"<workbook><bookViews><workbookView activeTab="2"/></bookViews><definedNames><definedName name="_xlnm.Print_Area" localSheetId="1">'Lab &amp; QC'!$A$8:$AA$150</definedName><definedName name="Other">A1</definedName></definedNames></workbook>"#;
        let layout = parse(xml).unwrap();
        assert_eq!(layout.active_sheet, 2);
        assert_eq!(layout.areas, vec![(1, "'Lab & QC'!$A$8:$AA$150".into())]);
        assert_eq!(
            normalize(
                "'O''Brien, Lab'!$A$1:$D$20,'O''Brien, Lab'!$F$1:$H$20",
                "O'Brien, Lab"
            )
            .unwrap(),
            "A1:D20,F1:H20"
        );
        for raw in [
            "Sheet2!A1:B2",
            "[other.xlsx]Sheet1!A1:B2",
            "A1:XFD1048576",
            "B9:A1",
            "A1:B0",
            "A1:ZZZ99999",
            "OFFSET(A1,0,0)",
            "A:J",
        ] {
            assert!(normalize(raw, "Sheet1").is_err(), "{raw}");
        }
    }
}
