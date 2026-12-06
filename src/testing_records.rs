//! Testing-record names and Excel-to-PDF preparation, independent of report-v13 rules.
use crate::{
    config, native_pdf,
    scan_jobs::{Job, Jobs},
};
use anyhow::{ensure, Context, Result};
use calamine::{Data, Reader};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
    time::{Duration, Instant},
};
static JOBS: OnceLock<Jobs> = OnceLock::new();
fn jobs() -> &'static Jobs {
    JOBS.get_or_init(Jobs::default)
}
pub fn has_active() -> bool {
    jobs().has_active()
}
fn reply(r: Result<Value>) -> Value {
    r.unwrap_or_else(|e| json!({"ok":false,"error":format!("{e:#}")}))
}
pub(crate) fn codes(text: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(?i)\b(?:\d{2}-\d{5,7}|IRM\d{4}-\d{2})\b").unwrap();
    let mut out = vec![];
    for m in re.find_iter(text) {
        let s = m.as_str().to_uppercase();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}
pub(crate) fn make_name(codes: &[String], elements: &[String], fat: bool) -> Result<String> {
    ensure!(!codes.is_empty(), "Chưa nhận diện được mã mẫu trong hồ sơ");
    ensure!(
        fat || !elements.is_empty(),
        "Chưa xác định được chỉ tiêu có kết quả. Hãy kiểm tra tên dự kiến"
    );
    let name = if fat {
        format!("{}_FAT_RECORD.pdf", codes.join(" "))
    } else {
        format!(
            "{}_{}_Testing record.pdf",
            codes.join(" "),
            elements.join(" ")
        )
    };
    valid_name(&name)?;
    Ok(name)
}
pub(crate) fn valid_name(name: &str) -> Result<()> {
    ensure!(
        name.ends_with(".pdf") && !name.trim_matches(|c| c == ' ' || c == '.').is_empty(),
        "Tên phải có đuôi .pdf"
    );
    ensure!(
        !name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
            && name.encode_utf16().count() <= 240
            && !name.ends_with(['.', ' ']),
        "Tên PDF không hợp lệ hoặc dài quá 240 ký tự"
    );
    ensure!(
        ![
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
            "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
        ]
        .contains(
            &name
                .split('.')
                .next()
                .unwrap_or("")
                .to_ascii_uppercase()
                .as_str()
        ),
        "Tên file dành riêng cho Windows"
    );
    Ok(())
}
pub fn workbook(body: &Value) -> Value {
    match crate::record_templates::load() {
        Ok(settings) => workbook_using(body, &settings),
        Err(e) => json!({"ok":false,"error":format!("Config mẫu lỗi: {e}")}),
    }
}
pub fn workbook_using(body: &Value, templates: &crate::record_templates::Settings) -> Value {
    reply((|| {
        let path = PathBuf::from(body["path"].as_str().context("Chọn file Excel")?);
        ensure!(
            path.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("xlsx")),
            "Chọn workbook .xlsx"
        );
        ensure!(
            fs::metadata(&path)?.len() <= 80 * 1024 * 1024,
            "Workbook quá lớn (tối đa 80 MB)"
        );
        let mut book = calamine::open_workbook_auto(&path)?;
        let names = book.sheet_names();
        let layout = crate::workbook_layout::read(&path)?;
        let configured = templates
            .templates
            .iter()
            .filter(|t| t.enabled)
            .find_map(|t| {
                t.excel
                    .as_ref()
                    .and_then(|x| x.sheets.iter().find(|s| names.contains(s)).cloned())
            });
        let selected = body["sheet"]
            .as_str()
            .map(str::to_owned)
            .or(configured)
            .unwrap_or_else(|| {
                layout
                    .areas
                    .first()
                    .and_then(|(i, _)| names.get(*i))
                    .or_else(|| names.get(layout.active_sheet))
                    .or_else(|| names.first())
                    .cloned()
                    .unwrap_or_default()
            });
        let data = book.worksheet_range(&selected)?;
        ensure!(
            data.get_size().0 <= 30000 && data.get_size().1 <= 200,
            "Sheet vượt giới hạn 30.000 dòng / 200 cột"
        );
        let matched = templates.templates.iter().find(|t| {
            t.enabled
                && t.excel
                    .as_ref()
                    .is_some_and(|x| x.sheets.contains(&selected))
        });
        let plan = matched
            .map(|t| crate::record_templates::excel(t, &data))
            .transpose()?;
        let mut range = plan.as_ref().map(|p| p.range.clone()).unwrap_or_default();
        let mut range_source = if range.is_empty() {
            "manual"
        } else {
            "template"
        };
        let mut layout_warning = String::new();
        let index = names
            .iter()
            .position(|s| s == &selected)
            .context("Sheet không tồn tại")?;
        if let Some((_, area)) = layout.areas.iter().find(|(i, _)| *i == index) {
            match crate::workbook_layout::normalize(area, &selected) {
                Ok(value) => {
                    range = value;
                    range_source = "excel-print-area";
                }
                Err(e) => {
                    layout_warning = format!(
                    "Vùng in Excel chưa hỗ trợ ({e}). Kiểm tra và nhập vùng in trước khi xuất. "
                )
                }
            }
        }
        if range.is_empty() {
            if let (Some((r, c)), Some((er, ec))) = (data.start(), data.end()) {
                if data.cells().any(|(_, _, v)| !matches!(v, Data::Empty)) {
                    range = format!(
                        "{}{}:{}{}",
                        column_name(c + 1),
                        r + 1,
                        column_name(ec + 1),
                        er + 1
                    );
                    range_source = "used-range";
                    layout_warning.push_str("Chưa có vùng in đã lưu: đang gợi ý theo vùng dữ liệu, cần kiểm tra số trang. ");
                }
            }
        }
        let errors = data
            .cells()
            .filter(|(_, _, v)| matches!(v, Data::Error(_)))
            .count();
        let mut output=plan.as_ref().map(crate::record_templates::metadata).unwrap_or_else(||json!({"name":"","codes":[],"elements":[],"kind":"custom","templateReady":false,"codePattern":crate::record_templates::CODE_PATTERN,"uppercaseCodes":true,"warning":""}));
        let warning = format!(
            "{}{}{}",
            output["warning"].as_str().unwrap_or(""),
            layout_warning,
            if errors > 0 {
                format!(" Sheet có {errors} ô lỗi (#N/A, #REF!…). Xem kỹ PDF trước khi lưu.")
            } else {
                String::new()
            }
        );
        for(key,value)in json!({"ok":true,"fingerprint":crate::version_store::hash_file(&path)?.1,"path":path,"sheets":names,"sheet":selected,"range":range,"rangeSource":range_source,"nameSource":"local","warning":warning,"aiNote":"","model":"","fallbackReason":"","note":"Xuất bằng Microsoft Excel, dùng giá trị đã lưu và bố cục vùng in. Cần Excel trên máy."}).as_object().unwrap(){output[key]=value.clone();}
        Ok(output)
    })())
}
fn column_name(mut c: u32) -> String {
    let mut s = String::new();
    while c > 0 {
        c -= 1;
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        c /= 26;
    }
    s
}
fn directory(id: &str) -> Result<PathBuf> {
    uuid::Uuid::parse_str(id)?;
    Ok(config::base_dir().join("record_cache").join(id))
}
pub fn save(body: &Value) -> Value {
    reply((|| {
        let dir = directory(body["id"].as_str().context("Chưa tạo PDF xem trước")?)?;
        let name = body["name"].as_str().context("Thiếu tên PDF")?;
        valid_name(name)?;
        let folder = PathBuf::from(body["folder"].as_str().context("Chọn thư mục lưu PDF")?);
        ensure!(folder.is_dir(), "Thư mục lưu chưa tồn tại");
        let src = dir.join("preview.pdf");
        ensure!(src.is_file(), "Bản xem trước hết hạn, hãy xuất lại");
        let dst = folder.join(name);
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dst)
            .context("Tên PDF đã tồn tại hoặc thư mục từ chối ghi")?;
        let result = (|| -> Result<()> {
            std::io::copy(&mut fs::File::open(&src)?, &mut out)?;
            out.flush()?;
            out.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            drop(out);
            let _ = fs::remove_file(&dst);
            result?;
        }
        Ok(json!({"ok":true,"path":dst,"name":name}))
    })())
}
pub fn status(id: &str, cursor: Option<usize>) -> Value {
    jobs().status(id, cursor)
}
pub fn cancel(body: &Value) -> Value {
    jobs().cancel(body)
}
pub fn start(body: Value) -> Value {
    let job = match jobs().begin(&body) {
        Ok(j) => j,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    let id = job.id.clone();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&body, &job)))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Không xử lý được hồ sơ")));
        job.finish(reply(result));
    });
    json!({"ok":true,"jobId":id})
}
fn run(body: &Value, job: &Job) -> Result<Value> {
    if body["operation"] == "inspect" {
        return crate::record_intelligence::inspect(body, &job.token);
    }
    if body["operation"] == "template-draft" {
        return crate::record_intelligence::template_draft(body, &job.token);
    }
    if body["operation"] == "template-test" {
        return crate::record_intelligence::template_test(body, &job.token);
    }
    if body["operation"] == "rename" {
        let templates = crate::record_templates::load()?;
        let paths = body["files"].as_array().context("Chọn PDF")?;
        ensure!(paths.len() <= 100, "Tối đa 100 PDF mỗi lượt");
        let mut items = vec![];
        for (i, p) in paths.iter().enumerate() {
            ensure!(!job.token.is_cancelled(), "Đã hủy đọc PDF");
            let path = PathBuf::from(p.as_str().context("Đường dẫn PDF không hợp lệ")?);
            ensure!(
                path.extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("pdf")),
                "Chọn file PDF"
            );
            let text = native_pdf::table_lines(&path, &job.token).map_err(anyhow::Error::msg)?;
            let mut raw_text = native_pdf::text_pages_cancelled(&path, Some(20), &job.token)
                .map_err(anyhow::Error::msg)?
                .join("\n");
            if raw_text.trim().is_empty() {
                raw_text = crate::record_intelligence::ocr_text(&path, 3, &job.token)?;
            }
            let plan = crate::record_templates::pdf(&templates, &raw_text, &text)?;
            let mut item=plan.as_ref().map(crate::record_templates::metadata).unwrap_or_else(||json!({"name":null,"codes":codes(&raw_text),"elements":[],"kind":"custom","templateReady":false,"codePattern":crate::record_templates::CODE_PATTERN,"uppercaseCodes":true,"warning":"Chưa nhận diện được mẫu hồ sơ; có thể dùng Gemini hoặc nhập tên."}));
            item["path"] = json!(path);
            item["oldName"] = json!(path.file_name().unwrap_or_default().to_string_lossy());
            item["nameSource"] = json!("local");
            crate::record_intelligence::pdf_name(body, &path, &raw_text, &mut item, &job.token)?;
            items.push(item.clone());
            job.event(json!({"kind":"append","items":[item]}));
            job.progress(
                json!({"completed":i+1,"total":paths.len(),"label":"Đang đọc biên bản PDF"}),
            );
        }
        return Ok(json!({"ok":true,"items":items}));
    }
    let path = PathBuf::from(body["path"].as_str().context("Chọn Excel")?);
    let plan = workbook(body);
    ensure!(
        plan["ok"] == true,
        "{}",
        plan["error"].as_str().unwrap_or("Không đọc được Excel")
    );
    ensure!(
        body["fingerprint"].as_str().is_some() && body["fingerprint"] == plan["fingerprint"],
        "File Excel đã thay đổi. Bỏ file khỏi danh sách và thêm lại để kiểm tra tên mới"
    );
    ensure!(body["operation"] == "export", "Thao tác hồ sơ không hợp lệ");
    let range = crate::workbook_layout::normalize(
        body["range"].as_str().unwrap_or(""),
        plan["sheet"].as_str().unwrap_or(""),
    )?;
    let id = uuid::Uuid::new_v4().to_string();
    let dir = directory(&id)?;
    fs::create_dir_all(&dir)?;
    let result = (|| -> Result<Value> {
        ensure!(!job.token.is_cancelled(), "Đã hủy xuất Excel");
        crate::workbook_snapshot::create(&path, &dir.join("source.xlsx"))?;
        ensure!(
            Some(crate::version_store::hash_file(&path)?.1.as_str())
                == body["fingerprint"].as_str(),
            "File Excel đã thay đổi trong khi tạo PDF"
        );
        ensure!(!job.token.is_cancelled(), "Đã hủy xuất Excel");
        fs::write(
            dir.join("plan.json"),
            serde_json::to_vec(&json!({"sheet":plan["sheet"],"range":range}))?,
        )?;
        job.progress(json!({"completed":0,"total":1,"label":"Excel đang tạo PDF xem trước…"}));
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--record-export-worker")
            .arg(dir.join("plan.json"))
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let started = Instant::now();
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if job.token.is_cancelled() || started.elapsed() > Duration::from_secs(120) {
                let _ = fs::write(dir.join("cancel"), b"1");
                let deadline = Instant::now() + Duration::from_secs(15);
                while !dir.join("excel.pid").exists()
                    && child.try_wait()?.is_none()
                    && Instant::now() < deadline
                {
                    std::thread::sleep(Duration::from_millis(80));
                }
                let _ = child.kill();
                let _ = child.wait();
                // PID is written by our dedicated Excel instance before it opens a workbook.
                if let Ok(pid) = fs::read_to_string(dir.join("excel.pid")) {
                    if let Ok(pid) = pid.trim().parse::<u32>() {
                        unsafe {
                            use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
                            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                                let _ = TerminateProcess(handle, 1);
                                let _ = CloseHandle(handle);
                            }
                        }
                    }
                }
                anyhow::bail!("{}", "Đã dừng xuất Excel (hủy hoặc quá 120 giây).");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let worker: Value = serde_json::from_slice(
            &fs::read(dir.join("result.json")).context("Excel chưa trả kết quả")?,
        )?;
        ensure!(
            worker["ok"] == true,
            "{}",
            worker["error"].as_str().unwrap_or("Không xuất được PDF")
        );
        let pages = native_pdf::text_pages_cancelled(&dir.join("preview.pdf"), None, &job.token)
            .map_err(anyhow::Error::msg)?;
        ensure!(
            !pages.is_empty() && pages.len() <= 50,
            "Vùng in tạo quá 50 trang. Chọn vùng in hẹp hơn"
        );
        ensure!(!job.token.is_cancelled(), "Đã hủy xuất PDF");
        Ok(
            json!({"ok":true,"id":id,"preview":dir.join("preview.pdf"),"pages":pages.len(),"name":plan["name"],"warning":plan["warning"]}),
        )
    })();
    for file in ["source.xlsx", "plan.json", "excel.pid", "result.json"] {
        let _ = fs::remove_file(dir.join(file));
    }
    if result.is_err() {
        let _ = fs::remove_file(dir.join("preview.pdf"));
    }
    result
}
