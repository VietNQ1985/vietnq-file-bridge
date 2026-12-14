//! User-selected bytes only. No path supplied by the browser is opened.
use crate::{document_input, local_ocr, native_pdf, scan_task::Cancellation};
use image::{DynamicImage, ImageFormat, ImageReader, RgbImage};
use serde_json::{json, Value};
use std::{fs, io::Cursor, path::{Path, PathBuf}, sync::Mutex};
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_PDF_PAGES: usize = 100;
const MAX_PIXELS: u64 = 20_000_000;
const INPUT_LIMIT: &str = "File vượt giới hạn 32 MiB.";
static OCR_BUSY: Mutex<()> = Mutex::new(());

struct TempPdf(PathBuf);
impl TempPdf {
    fn create(bytes: &[u8]) -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("tentamus-ocr-{}.pdf", uuid::Uuid::new_v4()));
        use std::io::Write;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|_| "Không tạo được tệp PDF tạm.")?;
        let temp = Self(path);
        let result = file.write_all(bytes);
        drop(file);
        result.map_err(|_| "Không ghi được tệp PDF tạm.")?;
        Ok(temp)
    }
}
impl Drop for TempPdf {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

fn format_extension(ext: &str) -> Result<String, String> {
    if ext.len() > 12 || !ext.bytes().all(|v| v.is_ascii_alphanumeric()) {
        return Err("Đuôi file không hợp lệ.".into());
    }
    Ok(ext.to_ascii_lowercase())
}
fn read_photo(bytes: &[u8], ext: &str) -> Result<RgbImage, String> {
    let format = match ext { "png" => ImageFormat::Png, _ => ImageFormat::Jpeg };
    if image::guess_format(bytes).ok() != Some(format) {
        return Err("Nội dung ảnh không khớp định dạng hoặc file bị hỏng.".into());
    }
    let dims = ImageReader::with_format(Cursor::new(bytes), format).into_dimensions()
        .map_err(|_| "Không đọc được kích thước ảnh.")?;
    if dims.0 == 0 || dims.1 == 0 || u64::from(dims.0) * u64::from(dims.1) > MAX_PIXELS {
        return Err("Ảnh quá lớn. Hãy giảm kích thước rồi thử lại.".into());
    }
    ImageReader::with_format(Cursor::new(bytes), format).decode()
        .map(|v| v.to_rgb8()).map_err(|_| "Không giải mã được ảnh.".into())
}
fn has_words(text: &str) -> bool { text.chars().any(char::is_alphanumeric) }

fn ocr_photo(image: RgbImage, language: &str, token: &Cancellation) -> Result<String, String> {
    let mut output = Cursor::new(Vec::new());
    let rgb = DynamicImage::ImageRgb8(image);
    rgb.write_to(&mut output, ImageFormat::Png)
        .map_err(|_| "Không chuẩn bị được ảnh OCR.")?;
    match native_pdf::ocr_cancelled(output.get_ref(), language, "--psm 3", 300, token) {
        Ok(text) if has_words(&text) => Ok(text),
        // RapidOCR ships with the existing app; no Gemini or new model is used.
        result => match local_ocr::recognize(rgb.as_rgb8().expect("constructed from RGB image"), token) {
            Ok(ocr) => Ok(ocr.lines.into_iter().map(|line| line.text).collect::<Vec<_>>().join("\n")),
            Err(_) => result.map_err(|_| "Không chạy được OCR trên máy. Kiểm tra bộ PDF/OCR của Tentamus.".into()),
        },
    }
}

fn read_pdf(bytes: &[u8], language: &str, force: bool, token: &Cancellation) -> Result<(String, &'static str, Vec<String>), String> {
    if document_input::validate_binary("pdf", bytes).is_err() {
        return Err("Nội dung file không phải PDF hợp lệ.".into());
    }
    let temp = TempPdf::create(bytes)?;
    let pages = native_pdf::text_pages_cancelled(&temp.0, Some(MAX_PDF_PAGES + 1), token)?;
    if pages.len() > MAX_PDF_PAGES {
        return Err("PDF quá 100 trang. Anh tách file thành các phần rồi thử lại.".into());
    }
    let mut out = String::new();
    let mut warnings = Vec::new();
    let mut extracted = false;
    let mut scanned = false;
    let count = pages.len();
    for (idx, native) in pages.into_iter().enumerate() {
        token.check()?;
        if out.len() > document_input::MAX_CHARS * 4 {
            warnings.push("Kết quả quá dài; chưa đọc hết PDF. Hãy tách nhỏ để đọc phần còn lại.".into());
            break;
        }
        let text = if !force && has_words(&native) {
            extracted = true;
            native
        } else {
            scanned = true;
            let (img, _, _) = native_pdf::render_rgb(&temp.0, idx, 3.0, 2350., 1., token)?;
            match ocr_photo(img, language, token) {
                Ok(text) if has_words(&text) => text,
                Ok(_) => { warnings.push(format!("Trang {}: không thấy chữ.", idx + 1)); continue; }
                Err(_) => { warnings.push(format!("Trang {}: OCR chưa đọc được.", idx + 1)); continue; }
            }
        };
        if count > 1 {
            out.push_str(&format!("=== Trang {} ===\n", idx + 1));
        }
        out.push_str(text.trim());
        out.push_str("\n\n");
    }
    if out.trim().is_empty() && !warnings.is_empty() {
        return Err("Không đọc được chữ trong PDF. Kiểm tra chất lượng bản scan hoặc bộ OCR.".into());
    }
    let mode = match (extracted, scanned) { (true, true) => "mixed", (_, true) => "ocr", _ => "text" };
    Ok((out, mode, warnings))
}

pub fn process(ext: &str, language: &str, force: bool, bytes: &[u8]) -> Result<Value, String> {
    if bytes.is_empty() { return Err("File rỗng.".into()); }
    if bytes.len() > MAX_BYTES { return Err(INPUT_LIMIT.into()); }
    let language = match language {
        "vie+eng" | "vie" | "eng" => language,
        _ => return Err("Ngôn ngữ OCR không được hỗ trợ.".into()),
    };
    let ext = format_extension(ext)?;
    let _guard = OCR_BUSY.try_lock().map_err(|_| "OCR đang đọc một file khác. Thử lại sau khi file đó xong.")?;
    let token = Cancellation::default();
    let (text, mode, mut warnings) = match ext.as_str() {
        "pdf" => read_pdf(bytes, language, force, &token)?,
        "png" | "jpg" | "jpeg" => (ocr_photo(read_photo(bytes, &ext)?, language, &token)?, "ocr", Vec::new()),
        _ => {
            let file = if ext.is_empty() { "input".to_string() } else { format!("input.{ext}") };
            let text = document_input::read_text(Path::new(&file), bytes).map_err(|error| {
                if document_input::is_office(&ext) { error } else {
                    "Không đọc được định dạng hoặc bảng mã này. Hãy chuyển sang PDF, PNG, JPG hoặc TXT UTF-8 rồi thử lại.".into()
                }
            })?;
            if document_input::is_office(&ext) {
                (text, "text", vec!["Chỉ trích chữ có sẵn trong tài liệu Office; muốn OCR ảnh bên trong, hãy xuất tài liệu sang PDF.".into()])
            } else { (text, "text", Vec::new()) }
        }
    };
    if !has_words(&text) && mode != "text" {
        return Err("Không nhận ra chữ trong file. Thử dùng ảnh rõ hơn hoặc chọn lại ngôn ngữ.".into());
    }
    let text = document_input::nonempty_text(&text)?;
    if text.chars().count() >= document_input::MAX_CHARS {
        warnings.push("Kết quả đạt giới hạn 120.000 ký tự. Chia nhỏ file nếu cần phần còn lại.".into());
    }
    Ok(json!({"ok":true,"text":text,"mode":mode,"warnings":warnings}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_selected_bytes_and_rejects_unsupported_inputs() {
        let r = process("SQL", "vie+eng", false, "Mã mẫu 01: 0.10 mg/kg".as_bytes()).unwrap();
        assert_eq!(r["text"], "Mã mẫu 01: 0.10 mg/kg");
        assert_eq!(r["mode"], "text");
        assert!(process("exe", "vie", false, b"MZ\0\x00\x01").is_err());
        assert!(process("../txt", "vie", false, b"not a path").is_err());
        assert!(process("txt", "--help", false, b"no arguments").is_err());
        assert!(process("pdf", "eng", false, b"fake").is_err());
        assert!(process("png", "eng", false, b"fake").is_err());
        assert!(process("txt", "eng", false, b"").is_err());
        if native_pdf::resources().join("pdfium.dll").is_file() {
            let pdf = include_bytes!("../tests/fixtures/embedded.pdf");
            let result = process("pdf", "vie+eng", false, pdf).unwrap();
            let content = result["text"].as_str().unwrap();
            assert_eq!(result["mode"], "text");
            assert!(content.contains("123456-01") && content.contains("123456-02"));
            assert!(content.contains("=== Trang 2 ==="));
            if native_pdf::resources().join("tesseract-ocr/tesseract.exe").is_file() {
                let scan = include_bytes!("../tests/fixtures/scanned.pdf");
                let result = process("pdf", "vie+eng", false, scan).unwrap();
                assert_eq!(result["mode"], "ocr");
                assert!(result["text"].as_str().unwrap().contains("123456-01"));
            }
        }
    }
}
