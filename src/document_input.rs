//! Local document readers. Never execute macros, embedded files or external links.
use calamine::Reader;
use quick_xml::{events::Event, Reader as XmlReader};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

pub const MAX_BYTES: usize = 18 * 1024 * 1024;
pub const MAX_CHARS: usize = 120_000;

pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn is_binary(ext: &str) -> bool {
    matches!(ext, "pdf" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp")
}

pub fn is_office(ext: &str) -> bool {
    matches!(
        ext,
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" | "docx" | "pptx" | "odt"
    )
}

pub fn validate_binary(ext: &str, bytes: &[u8]) -> Result<(), String> {
    let valid = match ext {
        "pdf" => bytes[..bytes.len().min(1024)]
            .windows(5)
            .any(|part| part == b"%PDF-"),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "bmp" => bytes.starts_with(b"BM"),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err("Nội dung file không khớp định dạng PDF/ảnh đã chọn; chưa gọi Gemini.".into())
    }
}

pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|_| {
        "Không mở được file. Kiểm tra đường dẫn, quyền đọc hoặc kết nối ổ mạng.".to_string()
    })?;
    if !file
        .metadata()
        .map_err(|_| "Không kiểm tra được file.")?
        .is_file()
    {
        return Err("Đường dẫn đang chọn là thư mục, không phải file.".into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Không đọc được nội dung file.".to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("File vượt giới hạn đọc AI 18 MB.".into());
    }
    if bytes.is_empty() {
        return Err("File rỗng; không có dữ liệu để phân tích.".into());
    }
    Ok(bytes)
}

pub fn nonempty_text(text: &str) -> Result<String, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("Không có nội dung đọc được trong file hoặc cache.".into());
    }
    Ok(text.chars().take(MAX_CHARS).collect())
}

fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let decoded = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if bytes.len() % 2 != 0 {
            return Err("File UTF-16 không hợp lệ.".into());
        }
        let little = bytes[0] == 0xff;
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|b| {
                if little {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            })
            .collect();
        String::from_utf16(&units).map_err(|_| "File UTF-16 không hợp lệ.")?
    } else {
        std::str::from_utf8(bytes).map_err(|_| "Định dạng nhị phân hoặc bảng mã này chưa có bộ đọc AI. Không gửi câu hỏi khi chưa đọc được tài liệu.")?.to_string()
    };
    if decoded
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\u{c}'))
    {
        return Err("File nhị phân chưa có bộ đọc AI; không có nội dung văn bản hợp lệ.".into());
    }
    nonempty_text(&decoded)
}

fn check_archive(bytes: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>, String> {
    let archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| "Không đọc được cấu trúc tài liệu Office.".to_string())?;
    if archive.len() > 5000 || archive.decompressed_size().unwrap_or(u128::MAX) > 32 * 1024 * 1024 {
        return Err(
            "Tài liệu Office vượt giới hạn giải nén an toàn 32 MB / 5.000 thành phần.".into(),
        );
    }
    Ok(archive)
}

fn xml_text(xml: &str) -> Result<String, String> {
    let mut reader = XmlReader::from_str(xml);
    let mut text = String::new();
    loop {
        match reader
            .read_event()
            .map_err(|_| "XML của tài liệu không hợp lệ.")?
        {
            Event::Text(value) => text.push_str(
                &value
                    .decode()
                    .map_err(|_| "Không giải mã được văn bản Office.")?,
            ),
            Event::CData(value) => text.push_str(
                &value
                    .decode()
                    .map_err(|_| "Không giải mã được văn bản Office.")?,
            ),
            Event::GeneralRef(value) => {
                let entity = value.decode().map_err(|_| "XML entity không hợp lệ.")?;
                let escaped = format!("&{};", entity);
                text.push_str(
                    &quick_xml::escape::unescape(&escaped)
                        .map_err(|_| "XML entity không được hỗ trợ.")?,
                );
            }
            Event::End(value) => match value.local_name().as_ref() {
                b"p" | b"tr" | b"table-row" => text.push('\n'),
                b"tc" | b"table-cell" => text.push('\t'),
                _ => {}
            },
            Event::Empty(value) => {
                if matches!(value.local_name().as_ref(), b"br" | b"tab" | b"line-break") {
                    text.push('\n');
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(text)
}

pub fn read_text(path: &Path, bytes: &[u8]) -> Result<String, String> {
    let ext = extension(path);
    if matches!(ext.as_str(), "xlsx" | "xls" | "xlsm" | "xlsb" | "ods") {
        if ext != "xls" {
            let _ = check_archive(bytes)?;
        }
        let mut book =
            calamine::open_workbook_auto_from_rs(Cursor::new(bytes.to_vec())).map_err(|_| {
                "Không đọc được bảng tính. File có thể hỏng hoặc được bảo vệ bằng mật khẩu."
            })?;
        let mut out = String::new();
        for name in book.sheet_names().to_vec() {
            let sheet = book
                .worksheet_range(&name)
                .map_err(|_| "Không đọc được trang tính.")?;
            let mut cells = String::new();
            for row in sheet.rows() {
                if out.len() + cells.len() > MAX_CHARS * 4 {
                    break;
                }
                cells.push_str(
                    &row.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("\t"),
                );
                cells.push('\n');
            }
            if !cells.trim().is_empty() {
                out.push_str(&format!("=== Sheet: {name} ===\n{cells}\n"));
            }
            if out.len() > MAX_CHARS * 4 {
                break;
            }
        }
        return nonempty_text(&out);
    }
    if matches!(ext.as_str(), "docx" | "pptx" | "odt") {
        let mut archive = check_archive(bytes)?;
        let all_names = archive
            .file_names()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Tên thành phần Office không hợp lệ.")?;
        let mut names: Vec<String> = all_names
            .into_iter()
            .filter(|name| match ext.as_str() {
                "docx" => {
                    name.as_ref() == "word/document.xml"
                        || name.starts_with("word/header")
                        || name.starts_with("word/footer")
                }
                "pptx" => name.starts_with("ppt/slides/slide") && name.ends_with(".xml"),
                _ => name.as_ref() == "content.xml",
            })
            .map(|name| name.into_owned())
            .collect();
        names.sort_by_key(|name| {
            let number = name
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse::<usize>()
                .unwrap_or(0);
            (number, name.clone())
        });
        let mut out = String::new();
        for name in names {
            let mut xml = String::new();
            archive
                .by_name(&name)
                .map_err(|_| "Thiếu thành phần tài liệu.")?
                .take(32 * 1024 * 1024 + 1)
                .read_to_string(&mut xml)
                .map_err(|_| "Không đọc được nội dung Office.")?;
            let content = xml_text(&xml)?;
            if !content.trim().is_empty() {
                out.push_str(&content);
                out.push('\n');
            }
            if out.len() > MAX_CHARS * 4 {
                break;
            }
        }
        return nonempty_text(&out);
    }
    // Text is detected by its contents, so .sql/.yaml/.dat and extensionless
    // UTF-8/UTF-16 files work without pretending arbitrary binaries are text.
    decode_text(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in parts {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
    #[test]
    fn refuses_empty_binary_and_invalid_text() {
        assert!(read_text(Path::new("blank.txt"), b"  \r\n").is_err());
        assert!(read_text(Path::new("data.exe"), b"MZ\0\0binary").is_err());
        assert_eq!(
            read_text(Path::new("sample.any"), "Kết quả: 12".as_bytes()).unwrap(),
            "Kết quả: 12"
        );
        assert_eq!(decode_text(&[255, 254, 65, 0, 66, 0]).unwrap(), "AB");
    }
    #[test]
    fn reads_word_slides_and_spreadsheets_without_cloud() {
        let word = archive(&[(
            "word/document.xml",
            r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Kết quả A &amp; B</w:t></w:r></w:p><w:tr><w:tc><w:p><w:r><w:t>12.5</w:t></w:r></w:p></w:tc></w:tr></w:body></w:document>"#,
        )]);
        let text = read_text(Path::new("lab.docx"), &word).unwrap();
        assert!(text.contains("Kết quả A & B"));
        assert!(text.contains("12.5"));
        let slides = archive(&[
            ("ppt/slides/slide10.xml", "<p><t>Trang 10</t></p>"),
            ("ppt/slides/slide2.xml", "<p><t>Trang 2</t></p>"),
        ]);
        assert_eq!(
            read_text(Path::new("lab.pptx"), &slides).unwrap(),
            "Trang 2\n\nTrang 10"
        );
        let empty = archive(&[("word/document.xml", "<document><p> </p></document>")]);
        assert!(read_text(Path::new("empty.docx"), &empty).is_err());
        let xlsx = archive(&[
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Kết quả" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>TEST SAMPLE</t></is></c><c r="B1"><v>12.5</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let text = read_text(Path::new("lab.xlsx"), &xlsx).unwrap();
        assert!(text.contains("TEST SAMPLE\t12.5"));
        assert!(text.contains("Sheet: Kết quả"));
    }
}
