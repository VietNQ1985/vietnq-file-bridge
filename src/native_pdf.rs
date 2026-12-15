//! Native PDFium rendering/text and Tesseract OCR. No interpreter or worker process.
use crate::scan_task::Cancellation;
use image::{DynamicImage, ImageFormat, RgbImage};
use libloading::Library;
use parking_lot::Mutex;
use std::os::windows::process::CommandExt;
use std::{
    ffi::{c_char, c_int, c_void},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    time::{Duration, Instant},
};

pub fn resources() -> PathBuf {
    #[cfg(test)]
    {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/native/PDFRenamer")
    }
    #[cfg(not(test))]
    {
        crate::config::base_dir().join("PDFRenamer")
    }
}

type Handle = *mut c_void;

struct Pdfium {
    _library: Library,
    load: unsafe extern "C" fn(*const c_void, usize, *const c_char) -> Handle,
    close: unsafe extern "C" fn(Handle),
    count: unsafe extern "C" fn(Handle) -> c_int,
    page: unsafe extern "C" fn(Handle, c_int) -> Handle,
    close_page: unsafe extern "C" fn(Handle),
    width: unsafe extern "C" fn(Handle) -> f64,
    height: unsafe extern "C" fn(Handle) -> f64,
    text: unsafe extern "C" fn(Handle) -> Handle,
    close_text: unsafe extern "C" fn(Handle),
    char_count: unsafe extern "C" fn(Handle) -> c_int,
    get_text: unsafe extern "C" fn(Handle, c_int, c_int, *mut u16) -> c_int,
    unicode: unsafe extern "C" fn(Handle, c_int) -> u32,
    char_box: unsafe extern "C" fn(Handle, c_int, *mut f64, *mut f64, *mut f64, *mut f64) -> c_int,
    bitmap: unsafe extern "C" fn(c_int, c_int, c_int) -> Handle,
    fill: unsafe extern "C" fn(Handle, c_int, c_int, c_int, c_int, u32) -> c_int,
    render: unsafe extern "C" fn(Handle, Handle, c_int, c_int, c_int, c_int, c_int, c_int),
    buffer: unsafe extern "C" fn(Handle) -> *mut c_void,
    stride: unsafe extern "C" fn(Handle) -> c_int,
    close_bitmap: unsafe extern "C" fn(Handle),
}

impl Pdfium {
    fn load() -> Result<Self, String> {
        unsafe {
            let library = Library::new(resources().join("pdfium.dll"))
                .map_err(|e| format!("Không nạp được PDFium native: {e}"))?;
            macro_rules! function {
                ($name:literal) => {
                    *library
                        .get(concat!($name, "\0").as_bytes())
                        .map_err(|e| e.to_string())?
                };
            }
            let init: unsafe extern "C" fn() = function!("FPDF_InitLibrary");
            init();
            Ok(Self {
                load: function!("FPDF_LoadMemDocument64"),
                close: function!("FPDF_CloseDocument"),
                count: function!("FPDF_GetPageCount"),
                page: function!("FPDF_LoadPage"),
                close_page: function!("FPDF_ClosePage"),
                width: function!("FPDF_GetPageWidth"),
                height: function!("FPDF_GetPageHeight"),
                text: function!("FPDFText_LoadPage"),
                close_text: function!("FPDFText_ClosePage"),
                char_count: function!("FPDFText_CountChars"),
                get_text: function!("FPDFText_GetText"),
                unicode: function!("FPDFText_GetUnicode"),
                char_box: function!("FPDFText_GetCharBox"),
                bitmap: function!("FPDFBitmap_Create"),
                fill: function!("FPDFBitmap_FillRect"),
                render: function!("FPDF_RenderPageBitmap"),
                buffer: function!("FPDFBitmap_GetBuffer"),
                stride: function!("FPDFBitmap_GetStride"),
                close_bitmap: function!("FPDFBitmap_Destroy"),
                _library: library,
            })
        }
    }
}

// PDFium is not thread safe. All handles are created, used and closed while
// holding this single lock; no raw PDFium handle can escape the guarded scope.
static PDFIUM: OnceLock<Result<Mutex<Pdfium>, String>> = OnceLock::new();

fn with_document<T>(
    path: &Path,
    token: &Cancellation,
    action: impl FnOnce(&Pdfium, Handle, usize) -> Result<T, String>,
) -> Result<T, String> {
    token.check()?;
    let _io = token.io_guard();
    let data = fs::read(path).map_err(|e| format!("Không đọc được PDF: {e}"))?;
    token.check()?;
    let mutex = PDFIUM
        .get_or_init(|| Pdfium::load().map(Mutex::new))
        .as_ref()
        .map_err(Clone::clone)?;
    let api = loop {
        token.check()?;
        if let Some(guard) = mutex.try_lock_for(Duration::from_millis(40)) {
            break guard;
        }
    };
    token.check()?;
    unsafe {
        let document = (api.load)(data.as_ptr().cast(), data.len(), std::ptr::null());
        if document.is_null() {
            return Err("PDF bị hỏng, được mã hóa hoặc không đọc được.".into());
        }
        let count = (api.count)(document).max(0) as usize;
        let result = if count == 0 {
            Err("PDF không có trang.".into())
        } else {
            action(&api, document, count)
        };
        (api.close)(document);
        result
    }
}

/// Reconstruct visual rows for tables whose PDF text objects have arbitrary order.
pub fn table_lines(path: &Path, token: &Cancellation) -> Result<String, String> {
    with_document(path, token, |api, document, count| {
        let mut output = String::new();
        for index in 0..count.min(20) {
            token.check()?;
            unsafe {
                let page = (api.page)(document, index as c_int);
                if page.is_null() {
                    return Err("Không mở được trang PDF".into());
                }
                let text = (api.text)(page);
                if !text.is_null() {
                    let mut chars = Vec::new();
                    for i in 0..(api.char_count)(text).min(100000) {
                        if let Some(c) = char::from_u32((api.unicode)(text, i)) {
                            if c.is_control() || c.is_whitespace() {
                                continue;
                            }
                            let (mut left, mut right, mut bottom, mut top) = (0.0, 0.0, 0.0, 0.0);
                            if (api.char_box)(text, i, &mut left, &mut right, &mut bottom, &mut top)
                                != 0
                                && [left, right, bottom, top].iter().all(|v| v.is_finite())
                            {
                                chars.push((left, right, (bottom + top) / 2.0, c));
                            }
                        }
                    }
                    (api.close_text)(text);
                    chars.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.total_cmp(&b.0)));
                    let mut rows: Vec<Vec<(f64, f64, f64, char)>> = Vec::new();
                    for c in chars {
                        if let Some(row) =
                            rows.iter_mut().rev().find(|r| (r[0].2 - c.2).abs() < 2.2)
                        {
                            row.push(c);
                        } else {
                            rows.push(vec![c]);
                        }
                    }
                    for mut row in rows {
                        row.sort_by(|a, b| a.0.total_cmp(&b.0));
                        let mut previous = None;
                        for c in row {
                            if previous.is_some_and(|end| c.0 - end > 1.4) {
                                output.push(' ');
                            }
                            output.push(c.3);
                            previous = Some(c.1);
                        }
                        output.push('\n');
                    }
                }
                (api.close_page)(page);
            }
        }
        Ok(output)
    })
}

#[cfg(test)]
pub fn text_pages(path: &Path, limit: Option<usize>) -> Result<Vec<String>, String> {
    text_pages_cancelled(path, limit, &Cancellation::default())
}
pub fn text_pages_cancelled(
    path: &Path,
    limit: Option<usize>,
    token: &Cancellation,
) -> Result<Vec<String>, String> {
    with_document(path, token, |api, document, count| {
        let mut texts = Vec::new();
        for index in 0..limit.unwrap_or(count).min(count) {
            token.check()?;
            unsafe {
                let page = (api.page)(document, index as c_int);
                if page.is_null() {
                    return Err(format!("Không đọc được trang {}.", index + 1));
                }
                let text = (api.text)(page);
                let value = if text.is_null() {
                    String::new()
                } else {
                    let count = (api.char_count)(text).max(0);
                    if count > 20_000_000 {
                        (api.close_text)(text);
                        (api.close_page)(page);
                        return Err("Lớp chữ PDF quá lớn.".into());
                    }
                    let mut buffer = vec![0u16; count as usize + 1];
                    let written =
                        (api.get_text)(text, 0, count, buffer.as_mut_ptr()).max(0) as usize;
                    (api.close_text)(text);
                    String::from_utf16_lossy(&buffer[..written.min(buffer.len())])
                        .trim_end_matches('\0')
                        .replace("\r\n", "\n")
                };
                (api.close_page)(page);
                texts.push(value.trim().to_string());
            }
        }
        Ok(texts)
    })
}

pub struct RenderedPage {
    pub png: Vec<u8>,
    pub page: usize,
    pub count: usize,
}

pub fn render_page(
    path: &Path,
    index: usize,
    zoom: f64,
    fit_width: f64,
    top_ratio: f64,
) -> Result<RenderedPage, String> {
    render_page_cancelled(
        path,
        index,
        zoom,
        fit_width,
        top_ratio,
        &Cancellation::default(),
    )
}
pub fn render_page_cancelled(
    path: &Path,
    index: usize,
    zoom: f64,
    fit_width: f64,
    top_ratio: f64,
    token: &Cancellation,
) -> Result<RenderedPage, String> {
    let (image, page, count) = render_rgb(path, index, zoom, fit_width, top_ratio, token)?;
    token.check()?;
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(image)
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(RenderedPage { png: output.into_inner(), page, count })
}

// Keep OCR in RGB, and encode previews after releasing the PDFium lock.
pub(crate) fn render_rgb(
    path: &Path,
    index: usize,
    zoom: f64,
    fit_width: f64,
    top_ratio: f64,
    token: &Cancellation,
) -> Result<(RgbImage, usize, usize), String> {
    with_document(path, token, |api, document, count| unsafe {
        let index = index.min(count - 1);
        let page = (api.page)(document, index as c_int);
        if page.is_null() {
            return Err("Không đọc được trang PDF.".into());
        }
        let result = (|| {
            let pw = (api.width)(page);
            let ph = (api.height)(page);
            if !pw.is_finite() || !ph.is_finite() || pw <= 0.0 || ph <= 0.0 {
                return Err("Kích thước trang PDF không hợp lệ.".into());
            }
            let scale = if fit_width > 0.0 {
                (fit_width / pw).clamp(0.1, 3.0)
            } else {
                zoom.clamp(0.1, 8.34)
            };
            let width = (pw * scale).ceil() as usize;
            let full_height = (ph * scale).ceil() as usize;
            let height = (ph * scale * top_ratio.clamp(0.2, 1.0)).ceil() as usize;
            if width > 20000 || height > 20000 || width.saturating_mul(height) > 60_000_000 {
                return Err("Trang PDF quá lớn để dựng ảnh ở mức DPI/zoom này.".into());
            }
            let bitmap = (api.bitmap)(width as c_int, height as c_int, 0);
            if bitmap.is_null() {
                return Err("Không đủ bộ nhớ để dựng ảnh PDF.".into());
            }
            (api.fill)(bitmap, 0, 0, width as c_int, height as c_int, 0xffffffff);
            (api.render)(
                bitmap,
                page,
                0,
                0,
                width as c_int,
                full_height as c_int,
                0,
                1,
            ); // annotations
            let stride = (api.stride)(bitmap).max(0) as usize;
            let buffer = (api.buffer)(bitmap);
            if buffer.is_null() || stride < width * 4 {
                (api.close_bitmap)(bitmap);
                return Err("PDFium trả về ảnh không hợp lệ.".into());
            }
            let source = std::slice::from_raw_parts(buffer.cast::<u8>(), stride * height);
            let mut pixels = vec![0u8; width * height * 3];
            for y in 0..height {
                for x in 0..width {
                    let src = y * stride + x * 4;
                    let dst = (y * width + x) * 3;
                    pixels[dst..dst + 3].copy_from_slice(&[
                        source[src + 2],
                        source[src + 1],
                        source[src],
                    ]);
                }
            }
            (api.close_bitmap)(bitmap);
            let image = RgbImage::from_raw(width as u32, height as u32, pixels)
                .ok_or("Không tạo được ảnh PDF.")?;
            Ok((image, index, count))
        })();
        (api.close_page)(page);
        result
    })
}

pub fn ocr_cancelled(
    png: &[u8],
    language: &str,
    config: &str,
    dpi: u64,
    token: &Cancellation,
) -> Result<String, String> {
    ocr_with_engine(
        png, language, config, dpi, token, &resources().join("tesseract-ocr"),
    )
}
pub(crate) fn searchable_pdf(png: &[u8], language: &str, dpi: u64, token: &Cancellation) -> Result<Vec<u8>, String> {
    let data = ocr_bytes(
        png, language, "--psm 3", dpi, token, &resources().join("tesseract-ocr"), true,
    )?;
    if !data.starts_with(b"%PDF-") {
        return Err("OCR không tạo được PDF có lớp chữ.".into());
    }
    Ok(data)
}

fn ocr_with_engine(
    png: &[u8],
    language: &str,
    config: &str,
    dpi: u64,
    token: &Cancellation,
    engine: &Path,
) -> Result<String, String> {
    String::from_utf8(ocr_bytes(png, language, config, dpi, token, engine, false)?)
        .map_err(|e| e.to_string())
}

fn ocr_bytes(
    png: &[u8],
    language: &str,
    config: &str,
    dpi: u64,
    token: &Cancellation,
    engine: &Path,
    pdf: bool,
) -> Result<Vec<u8>, String> {
    token.check()?;
    let directory = std::env::temp_dir().join(format!("vfb-ocr-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&directory).map_err(|e| e.to_string())?;
    let result = (|| {
        let image = directory.join("page.png");
        let output = directory.join("text.txt");
        let errors = directory.join("stderr.txt");
        fs::write(&image, png).map_err(|e| e.to_string())?;
        let mut command = Command::new(engine.join("tesseract.exe"));
        command
            .current_dir(engine)
            // The Windows CLI narrows filename arguments to the active code page.
            // Pass already-open handles so Unicode TEMP paths survive unchanged.
            .args(["stdin", "stdout"])
            .arg("--tessdata-dir")
            .arg("tessdata")
            .arg("-l")
            .arg(language)
            .arg("--dpi")
            .arg(dpi.to_string());
        command.args(split_options(config)?);
        // Internal option only. Production Tesseract embeds its glyphless PDF font.
        if pdf { command.args(["-c", "tessedit_create_pdf=1"]); }
        command
            .stdin(fs::File::open(&image).map_err(|e| e.to_string())?)
            .stdout(fs::File::create(&output).map_err(|e| e.to_string())?)
            .stderr(fs::File::create(&errors).map_err(|e| e.to_string())?)
            .creation_flags(0x08000000);
        let mut child = command
            .spawn()
            .map_err(|e| format!("Không chạy được Tesseract native: {e}"))?;
        let start = Instant::now();
        let status = loop {
            if token.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(crate::scan_task::CANCELLED.into());
            }
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break status,
                None if start.elapsed() > Duration::from_secs(180) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("OCR vượt thời gian 180 giây/trang.".into());
                }
                None => std::thread::sleep(Duration::from_millis(40)),
            }
        };
        if !status.success() {
            return Err(format!(
                "Lỗi OCR ({status}): {}",
                String::from_utf8_lossy(&fs::read(errors).unwrap_or_default()).trim()
            ));
        }
        fs::read(output).map_err(|e| e.to_string())
    })();
    // Only this uniquely created task directory is cleaned, never a source PDF.
    if let Ok(entries) = fs::read_dir(&directory) {
        for entry in entries.flatten() {
            let _ = fs::remove_file(entry.path());
        }
    }
    let _ = fs::remove_dir(directory);
    result
}

pub fn split_options(value: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    for ch in value.chars() {
        if Some(ch) == quote {
            quote = None;
        } else if quote.is_none() && (ch == '\'' || ch == '"') {
            quote = Some(ch);
        } else if ch.is_whitespace() && quote.is_none() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if quote.is_some() {
        return Err("Cấu hình Tesseract có dấu nháy chưa đóng.".into());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    // OCR must only return text, never change its input/output paths or write extra files.
    let mut i = 0;
    while i < tokens.len() {
        let option = &tokens[i];
        if ["--psm", "--oem"].contains(&option.as_str()) {
            i += 1;
            let value = tokens.get(i).ok_or("Thiếu giá trị tùy chọn OCR.")?;
            let number: u32 = value.parse().map_err(|_| "Tùy chọn OCR phải là số.")?;
            if (option == "--psm" && number > 13) || (option == "--oem" && number > 3) {
                return Err("Tùy chọn OCR ngoài phạm vi hỗ trợ.".into());
            }
        } else if option == "-c" {
            i += 1;
            let value = tokens.get(i).ok_or("Thiếu cấu hình OCR.")?;
            let (key, _) = value
                .split_once('=')
                .ok_or("Cấu hình OCR phải có dạng key=value.")?;
            if key.starts_with("tessedit_create_")
                || key.contains("file")
                || key.contains("path")
                || key.contains("debug")
            {
                return Err("Cấu hình OCR không được tạo tệp phụ hoặc thay đường dẫn.".into());
            }
        } else {
            return Err(format!("Tùy chọn OCR chưa được hỗ trợ: {option}"));
        }
        i += 1;
    }
    Ok(tokens)
}

#[cfg(test)]
mod unicode_tests {
    use super::*;
    #[test]
    fn ocr_engine_folder_can_contain_vietnamese_characters() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("ocr-thử-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let link = root.join("engine");
        let target = resources()
            .join("tesseract-ocr")
            .to_string_lossy()
            .replace('/', "\\");
        let output = Command::new("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scanned.pdf");
        let png = render_page(&fixture, 0, 1.25, 0.0, 1.0).unwrap().png;
        let result = ocr_with_engine(
            &png,
            "vie+eng",
            "--psm 6",
            130,
            &Cancellation::default(),
            &link,
        );
        fs::remove_dir(&link).unwrap();
        fs::remove_dir(&root).unwrap();
        assert!(result.unwrap().contains("123456-01"));
    }
}
