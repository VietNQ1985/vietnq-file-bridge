//! Render a disposable workbook from its saved cell values.
// Excel can recalculate when printing or show stale-formula strike-through.
// Remove formula nodes from the rendering copy while retaining cached typed
// values, number formats, drawings, sheet layout and the original workbook.
use anyhow::{ensure, Result};
use quick_xml::{events::Event, Reader, Writer};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
fn xml(bytes: &[u8], relationships: bool) -> Result<Vec<u8>> {
    let mut reader = Reader::from_reader(bytes);
    let mut writer = Writer::new(Vec::new());
    let mut skip = 0u32;
    loop {
        let event = reader.read_event()?;
        match event {
            Event::Eof => break,
            Event::Start(ref e) if skip > 0 => {
                let _ = e;
                skip += 1;
            }
            Event::End(_) if skip > 0 => skip -= 1,
            _ if skip > 0 => {}
            Event::Start(ref e) if e.local_name().as_ref() == b"f" => skip = 1,
            Event::Empty(ref e) if e.local_name().as_ref() == b"f" => {}
            Event::Empty(ref e)
                if relationships
                    && e.attributes().flatten().any(|a| {
                        String::from_utf8_lossy(a.value.as_ref()).contains("calcChain")
                    }) => {}
            _ => writer.write_event(event)?,
        }
    }
    Ok(writer.into_inner())
}
pub fn create(source: &Path, destination: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(File::open(source)?)?;
    ensure!(archive.len() < 20000, "Workbook có quá nhiều thành phần");
    let mut output = zip::ZipWriter::new(File::create_new(destination)?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut total = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name()?.into_owned();
        if name.ends_with('/') || name == "xl/calcChain.xml" {
            continue;
        }
        ensure!(
            entry.size() <= 160 * 1024 * 1024,
            "Một thành phần Excel vượt giới hạn 160 MB"
        );
        total += entry.size();
        ensure!(
            total <= 500 * 1024 * 1024,
            "Workbook giải nén vượt giới hạn 500 MB"
        );
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let bytes = if name.starts_with("xl/worksheets/") && name.ends_with(".xml") {
            xml(&bytes, false)?
        } else if name == "[Content_Types].xml" || name == "xl/_rels/workbook.xml.rels" {
            xml(&bytes, true)?
        } else {
            bytes
        };
        output.start_file(name, options)?;
        std::io::copy(&mut Cursor::new(bytes), &mut output)?;
    }
    output.finish()?.sync_all()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_types_and_formats_survive_without_formulas() {
        let raw=br#"<worksheet><c r="A1" s="3"><f>SUM(A2:A3)</f><v>0.0048</v></c><c r="A2" t="e"><f t="shared"/><v>#N/A</v></c><c r="A3" t="str"><f>X()</f><v>26-081143</v></c></worksheet>"#;
        let result = String::from_utf8(xml(raw, false).unwrap()).unwrap();
        assert!(!result.contains("<f"));
        assert!(result.contains("s=\"3\""));
        assert!(result.contains("<v>0.0048</v>"));
        assert!(result.contains("t=\"e\""));
        assert!(result.contains("#N/A"));
        assert!(result.contains("26-081143"));
    }
}
