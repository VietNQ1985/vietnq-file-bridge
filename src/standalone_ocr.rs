//! User-selected bytes only. No path supplied by the browser is opened.
use crate::{document_input, document_ocr::{Report, StandaloneRepair}, local_ocr, native_pdf, scan_task::Cancellation};
use image::{ImageEncoder, ImageFormat, ImageReader, RgbImage};
use serde_json::{json, Value};
use std::{fs, io::Cursor, path::{Path, PathBuf}, sync::Mutex};
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_PDF_PAGES: usize = 100;
const MAX_GEMINI_SCAN_PAGES: usize = 12;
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

fn ocr_photo(image: &RgbImage, language: &str, token: &Cancellation) -> Result<String, String> {
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
        .map_err(|_| "Không chuẩn bị được ảnh OCR.")?;
    match native_pdf::ocr_cancelled(&png, language, "--psm 3", 300, token) {
        Ok(text) if has_words(&text) => Ok(text),
        result => match local_ocr::recognize(image, token) {
            Ok(ocr) => Ok(ocr.lines.into_iter().map(|line| line.text).collect::<Vec<_>>().join("\n")),
            Err(_) => result.map_err(|_| "Không chạy được OCR trên máy. Kiểm tra bộ PDF/OCR của Tentamus.".into()),
        },
    }
}

fn verified_repair(
    result: Result<(String, Report), String>,
    label: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    match result {
        Ok((text, report)) if !report.models.is_empty() && has_words(&text) => {
            if report.unresolved > 0 {
                warnings.push(format!("{label}: còn {} vùng chưa đọc rõ. Đối chiếu với ảnh gốc.", report.unresolved));
            }
            Some(text)
        }
        Ok((_, report)) if report.cloud_calls == 0 => None,
        _ => {
            warnings.push(format!("{label}: Gemini không trả được kết quả dùng được; giữ OCR trên máy."));
            None
        }
    }
}

#[derive(Default)]
struct ScanMode {
    repair: Option<StandaloneRepair>,
    inspected: usize,
    repaired: usize,
    warnings: Vec<String>,
}
impl ScanMode {
    fn scan(&mut self, image: &RgbImage, language: &str, index: usize, pdf: bool, token: &Cancellation) -> Result<String, String> {
        let label = if pdf { format!("Trang {}", index + 1) } else { "Ảnh".into() };
        if let Some(repair) = &self.repair {
            if self.inspected < MAX_GEMINI_SCAN_PAGES {
                self.inspected += 1;
                if let Some(text) = verified_repair(repair.page(image, index, token), &label, &mut self.warnings) {
                    self.repaired += 1;
                    return Ok(text);
                }
            } else if self.inspected == MAX_GEMINI_SCAN_PAGES {
                self.inspected += 1;
                self.warnings.push("Gemini hỗ trợ tối đa 12 trang scan mỗi file; các trang còn lại được OCR trên máy.".into());
            }
        }
        token.check()?;
        ocr_photo(image, language, token)
    }
}

fn read_pdf(bytes: &[u8], language: &str, force: bool, scan_mode: &mut ScanMode, token: &Cancellation) -> Result<(String, &'static str), String> {
    if document_input::validate_binary("pdf", bytes).is_err() {
        return Err("Nội dung file không phải PDF hợp lệ.".into());
    }
    let temp = TempPdf::create(bytes)?;
    let pages = native_pdf::text_pages_cancelled(&temp.0, Some(MAX_PDF_PAGES + 1), token)?;
    if pages.len() > MAX_PDF_PAGES {
        return Err("PDF quá 100 trang. Anh tách file thành các phần rồi thử lại.".into());
    }
    let mut out = String::new();
    let mut extracted = false;
    let mut scanned = false;
    let count = pages.len();
    for (idx, native) in pages.into_iter().enumerate() {
        token.check()?;
        if out.len() > document_input::MAX_CHARS * 4 {
            scan_mode.warnings.push("Kết quả quá dài; chưa đọc hết PDF. Hãy tách nhỏ để đọc phần còn lại.".into());
            break;
        }
        let text = if !force && has_words(&native) {
            extracted = true;
            native
        } else {
            scanned = true;
            let (img, _, _) = native_pdf::render_rgb(&temp.0, idx, 3.0, 2350., 1., token)?;
            match scan_mode.scan(&img, language, idx, true, token) {
                Ok(text) if has_words(&text) => text,
                Ok(_) => { scan_mode.warnings.push(format!("Trang {}: không thấy chữ.", idx + 1)); continue; }
                Err(_) => { scan_mode.warnings.push(format!("Trang {}: OCR chưa đọc được.", idx + 1)); continue; }
            }
        };
        if count > 1 {
            out.push_str(&format!("=== Trang {} ===\n", idx + 1));
        }
        out.push_str(text.trim());
        out.push_str("\n\n");
    }
    if out.trim().is_empty() && !scan_mode.warnings.is_empty() {
        return Err("Không đọc được chữ trong PDF. Kiểm tra chất lượng bản scan hoặc bộ OCR.".into());
    }
    let mode = match (extracted, scanned) { (true, true) => "mixed", (_, true) => "ocr", _ => "text" };
    Ok((out, mode))
}

// Build a static, searchable copy; each raster page remains whole behind invisible text.
const MAX_LAYOUT_PAGES: usize = 25;
pub const MAX_LAYOUT_OUTPUT: usize = 96 * 1024 * 1024;

pub fn preview_layout(bytes: &[u8], page: usize) -> Result<native_pdf::RenderedPage, String> {
    static PREVIEW_BUSY: Mutex<()> = Mutex::new(());
    let _guard = PREVIEW_BUSY.try_lock().map_err(|_| "Đang dựng trang xem trước. Anh thử lại sau.")?;
    let input = TempPdf::create(bytes)?;
    native_pdf::render_page(&input.0, page, 1.0, 1200.0, 1.0)
}

pub fn suggested_pdf_name(name: &str) -> String {
    let stem = name.trim().trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let stem: String = stem.chars().take(120).map(|c| {
        if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c }
    }).collect();
    let stem = stem.trim_matches('.');
    format!("{}-OCR.pdf", if stem.trim().is_empty() { "Tentamus" } else { stem })
}

fn add_layout_page(target: &mut lopdf::Document, pdf: &[u8], parent: lopdf::ObjectId) -> Result<lopdf::Object, String> {
    use lopdf::Object;
    let mut document = lopdf::Document::load_mem(pdf).map_err(|_| "PDF OCR của một trang không hợp lệ.")?;
    if document.get_pages().len() != 1 { return Err("Không nhận đủ trang từ OCR.".into()); }
    document.renumber_objects_with(target.max_id + 1);
    let id = *document.get_pages().get(&1).ok_or("Không tìm thấy trang OCR.")?;
    let mut page = document.get_dictionary(id).map_err(|_| "Không tìm thấy cấu trúc trang OCR.")?.clone();
    page.set("Parent", parent);
    // Tesseract emits local, self-contained page dictionaries. Avoid silently losing
    // data if a different generator starts putting these values in the parent tree.
    for key in [&b"MediaBox"[..], &b"Resources"[..], &b"Contents"[..]] {
        page.get(key).map_err(|_| "Trang OCR thiếu thông tin để giữ bố cục.")?;
    }
    for (key, object) in document.objects {
        if !matches!(object.type_name().unwrap_or(b""), b"Catalog" | b"Pages" | b"Page") {
            target.objects.insert(key, object);
        }
    }
    target.objects.insert(id, Object::Dictionary(page));
    target.max_id = document.max_id;
    Ok(Object::Reference(id))
}

fn layout_page(image: &RgbImage, dpi: u64, language: &str, token: &Cancellation) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
        .map_err(|_| "Không chuẩn bị được ảnh OCR.")?;
    native_pdf::searchable_pdf(&png, language, dpi, token)
}

pub fn process_layout(ext: &str, language: &str, force: bool, bytes: &[u8]) -> Result<Vec<u8>, String> {
    use lopdf::{dictionary, Document, Object};
    if bytes.is_empty() { return Err("File rỗng.".into()); }
    if bytes.len() > MAX_BYTES { return Err(INPUT_LIMIT.into()); }
    if !matches!(language, "vie+eng" | "vie" | "eng") { return Err("Ngôn ngữ OCR không được hỗ trợ.".into()); }
    let ext = format_extension(ext)?;
    let _guard = OCR_BUSY.try_lock().map_err(|_| "OCR đang đọc một file khác. Thử lại sau khi file đó xong.")?;
    let token = Cancellation::default();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
        let built = layout_page(&read_photo(bytes, &ext)?, 300, language, &token)?;
        if built.len() > MAX_LAYOUT_OUTPUT { return Err("PDF kết quả quá lớn.".into()); }
        return Ok(built);
    }
    if ext != "pdf" { return Err("Giữ bố cục chỉ nhận PDF hoặc ảnh. Với Office, anh xuất sang PDF trước.".into()); }
    document_input::validate_binary("pdf", bytes).map_err(|_| "Nội dung file không phải PDF hợp lệ.")?;
    let input = TempPdf::create(bytes)?;
    let pages = native_pdf::text_pages_cancelled(&input.0, Some(MAX_LAYOUT_PAGES + 1), &token)?;
    if pages.is_empty() { return Err("PDF không có trang.".into()); }
    if pages.len() > MAX_LAYOUT_PAGES { return Err("Chế độ giữ bố cục giới hạn 25 trang mỗi file. Anh tách PDF rồi thử lại.".into()); }
    if !force && pages.iter().all(|page| has_words(page)) {
        return Ok(bytes.to_vec());
    }
    let mut target = Document::with_version("1.5");
    let parent = target.new_object_id();
    let mut kids = Vec::with_capacity(pages.len());
    let mut total: usize = 0;
    for idx in 0..pages.len() {
        token.check()?;
        // PDF points ×3 corresponds to 216 DPI; retain the visual page size and orientation.
        let (img, _, _) = native_pdf::render_rgb(&input.0, idx, 3.0, 0.0, 1.0, &token)?;
        let page = layout_page(&img, 216, language, &token).map_err(|e| format!("Trang {}: {e}", idx + 1))?;
        total = total.saturating_add(page.len());
        if total > MAX_LAYOUT_OUTPUT { return Err("PDF kết quả quá lớn. Anh tách file rồi thử lại.".into()); }
        kids.push(add_layout_page(&mut target, &page, parent)?);
    }
    target.objects.insert(parent, Object::Dictionary(dictionary! {
        "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids
    }));
    let catalog = target.add_object(dictionary! { "Type" => "Catalog", "Pages" => parent });
    target.trailer.set("Root", catalog);
    let mut output = Vec::new();
    target.save_to(&mut output).map_err(|_| "Không lưu được PDF giữ bố cục.")?;
    if output.len() > MAX_LAYOUT_OUTPUT { return Err("PDF kết quả quá lớn. Anh tách file rồi thử lại.".into()); }
    Ok(output)
}

pub fn process(ext: &str, language: &str, force: bool, use_gemini: bool, bytes: &[u8]) -> Result<Value, String> {
    if bytes.is_empty() { return Err("File rỗng.".into()); }
    if bytes.len() > MAX_BYTES { return Err(INPUT_LIMIT.into()); }
    let language = match language {
        "vie+eng" | "vie" | "eng" => language,
        _ => return Err("Ngôn ngữ OCR không được hỗ trợ.".into()),
    };
    let ext = format_extension(ext)?;
    let _guard = OCR_BUSY.try_lock().map_err(|_| "OCR đang đọc một file khác. Thử lại sau khi file đó xong.")?;
    let token = Cancellation::default();
    let mut scan_mode = ScanMode::default();
    if use_gemini && matches!(ext.as_str(), "pdf" | "png" | "jpg" | "jpeg") {
        scan_mode.repair = StandaloneRepair::configured();
        if scan_mode.repair.is_none() {
            scan_mode.warnings.push("Chưa có API key Gemini trong Cấu hình; lượt này không dùng Gemini.".into());
        }
    }
    let (text, mode) = match ext.as_str() {
        "pdf" => read_pdf(bytes, language, force, &mut scan_mode, &token)?,
        "png" | "jpg" | "jpeg" => {
            let image = read_photo(bytes, &ext)?;
            (scan_mode.scan(&image, language, 0, false, &token)?, "ocr")
        },
        _ => {
            let file = if ext.is_empty() { "input".to_string() } else { format!("input.{ext}") };
            let text = document_input::read_text(Path::new(&file), bytes).map_err(|error| {
                if document_input::is_office(&ext) { error } else {
                    "Không đọc được định dạng hoặc bảng mã này. Hãy chuyển sang PDF, PNG, JPG hoặc TXT UTF-8 rồi thử lại.".into()
                }
            })?;
            if document_input::is_office(&ext) {
                scan_mode.warnings.push("Chỉ trích chữ có sẵn trong tài liệu Office; muốn OCR ảnh bên trong, hãy xuất tài liệu sang PDF.".into());
            }
            (text, "text")
        }
    };
    if !has_words(&text) && mode != "text" {
        return Err("Không nhận ra chữ trong file. Thử dùng ảnh rõ hơn hoặc chọn lại ngôn ngữ.".into());
    }
    let text = document_input::nonempty_text(&text)?;
    if text.chars().count() >= document_input::MAX_CHARS {
        scan_mode.warnings.push("Kết quả đạt giới hạn 120.000 ký tự. Chia nhỏ file nếu cần phần còn lại.".into());
    }
    Ok(json!({"ok":true,"text":text,"mode":mode,"warnings":scan_mode.warnings,"geminiPages":scan_mode.repaired}))
}

#[cfg(test)]
mod tests {
    use super::*;
    // The public methods intentionally reject concurrent production OCR requests.
    static OCR_TEST_LOCK: Mutex<()> = Mutex::new(());
    #[test]
    fn pdf_save_suggestion_sanitizes_names_without_removing_accents() {
        assert_eq!(suggested_pdf_name("Phiếu mẫu 01"), "Phiếu mẫu 01-OCR.pdf");
        assert_eq!(suggested_pdf_name(r"C:\report<>?"), "C__report___-OCR.pdf");
        assert_eq!(suggested_pdf_name(" \t.."), "Tentamus-OCR.pdf");
    }

    #[test]
    fn layout_pdf_keeps_native_pdf_and_rebuilds_scan_as_searchable_pages() {
        let _test = OCR_TEST_LOCK.lock().unwrap();
        assert!(process_layout("txt", "vie", false, b"no layout").is_err());
        let native = native_pdf::resources();
        if !native.join("pdfium.dll").is_file() || !native.join("tesseract-ocr/tesseract.exe").is_file() { return; }
        let embedded = include_bytes!("../tests/fixtures/embedded.pdf");
        assert_eq!(process_layout("pdf", "eng", false, embedded).unwrap(), embedded.to_vec());
        let scan = include_bytes!("../tests/fixtures/scanned.pdf");
        let result = process_layout("pdf", "eng", false, scan).unwrap();
        let input = TempPdf::create(scan).unwrap();
        let output = TempPdf::create(&result).unwrap();
        let original_pages = native_pdf::text_pages(&input.0, None).unwrap();
        let parsed = native_pdf::text_pages(&output.0, None).unwrap();
        assert_eq!(original_pages.len(), parsed.len());
        assert!(parsed[0].contains("123456-01"), "{:?}", parsed);
        let preview = preview_layout(&result, 0).unwrap();
        assert_eq!(preview.page, 0);
        assert_eq!(preview.count, parsed.len());
        assert!(image::load_from_memory(&preview.png).unwrap().width() > 0);
        let token = Cancellation::default();
        let (original, _, _) = native_pdf::render_rgb(&input.0, 0, 1.0, 0.0, 1.0, &token).unwrap();
        let (converted, _, _) = native_pdf::render_rgb(&output.0, 0, 1.0, 0.0, 1.0, &token).unwrap();
        assert!((original.width() as i64 - converted.width() as i64).abs() <= 1);
        assert!((original.height() as i64 - converted.height() as i64).abs() <= 1);
    }

    #[test]
    fn hybrid_result_never_replaces_local_text_with_errors() {
        let mut warnings = Vec::new();
        let text = verified_repair(Err("simulated rate limit".into()), "Trang 1", &mut warnings);
        assert!(text.is_none() && warnings[0].contains("giữ OCR trên máy"));
        let report = Report { models: vec!["fake".into()], unresolved: 1, cloud_calls: 1, ..Default::default() };
        assert_eq!(verified_repair(Ok(("Mã mẫu 01, kết quả <0.10 mg/kg".into(), report)), "Ảnh", &mut warnings).as_deref(),
            Some("Mã mẫu 01, kết quả <0.10 mg/kg"));
        assert!(warnings[1].contains("1 vùng"));
    }

    #[test]
    fn reads_selected_bytes_and_rejects_unsupported_inputs() {
        let _test = OCR_TEST_LOCK.lock().unwrap();
        let r = process("SQL", "vie+eng", false, false, "Mã mẫu 01: 0.10 mg/kg".as_bytes()).unwrap();
        assert_eq!(r["text"], "Mã mẫu 01: 0.10 mg/kg");
        assert_eq!(r["mode"], "text");
        assert!(process("exe", "vie", false, false, b"MZ\0\x00\x01").is_err());
        assert!(process("../txt", "vie", false, false, b"not a path").is_err());
        assert!(process("txt", "--help", false, false, b"no arguments").is_err());
        assert!(process("pdf", "eng", false, false, b"fake").is_err());
        assert!(process("png", "eng", false, false, b"fake").is_err());
        assert!(process("txt", "eng", false, false, b"").is_err());
        if native_pdf::resources().join("pdfium.dll").is_file() {
            let pdf = include_bytes!("../tests/fixtures/embedded.pdf");
            let result = process("pdf", "vie+eng", false, false, pdf).unwrap();
            let content = result["text"].as_str().unwrap();
            assert_eq!(result["mode"], "text");
            assert!(content.contains("123456-01") && content.contains("123456-02"));
            assert!(content.contains("=== Trang 2 ==="));
            if native_pdf::resources().join("tesseract-ocr/tesseract.exe").is_file() {
                let scan = include_bytes!("../tests/fixtures/scanned.pdf");
                let result = process("pdf", "vie+eng", false, false, scan).unwrap();
                assert_eq!(result["mode"], "ocr");
                assert!(result["text"].as_str().unwrap().contains("123456-01"));
            }
        }
    }
}
