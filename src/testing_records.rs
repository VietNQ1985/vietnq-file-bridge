//! Testing-record names and Excel-to-PDF preparation, independent of report-v13 rules.
use crate::{
    config, native_pdf,
    scan_jobs::{Job, Jobs},
};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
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
fn record_cache_root() -> PathBuf {
    let dir = config::base_dir().join("record_cache");
    let _ = fs::create_dir_all(&dir);
    dir
}
fn record_cache_stats_in(root: &std::path::Path) -> (usize, f64) {
    let Ok(entries) = fs::read_dir(root) else {
        return (0, 0.0);
    };
    let mut dirs = 0usize;
    let mut total = 0u64;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs += 1;
            if let Ok(sub) = fs::read_dir(&p) {
                for f in sub.flatten() {
                    if let Ok(m) = f.metadata() {
                        if m.is_file() {
                            total += m.len();
                        }
                    }
                }
            }
        } else if let Ok(m) = e.metadata() {
            if m.is_file() {
                total += m.len();
            }
        }
    }
    (dirs, (total as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
}
pub fn record_cache_stats() -> (usize, f64) {
    record_cache_stats_in(&record_cache_root())
}
pub fn clear_record_cache() {
    if has_active() {
        return;
    }
    let root = record_cache_root();
    if let Ok(entries) = fs::read_dir(&root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
}
fn prune_record_cache_in(root: &std::path::Path, max_age_days: u64) -> usize {
    let max_age_secs = max_age_days.saturating_mul(86_400);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0usize;
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let mtime = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(now);
        if now.saturating_sub(mtime) > max_age_secs && fs::remove_dir_all(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}
pub fn prune_old_record_cache(max_age_days: u64) {
    if has_active() {
        return;
    }
    let _ = prune_record_cache_in(&record_cache_root(), max_age_days);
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
pub(crate) fn collect_folder_pdfs(folder: &std::path::Path) -> Result<Vec<PathBuf>> {
    ensure!(folder.is_dir(), "Thư mục không tồn tại");
    let mut out = vec![];
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            out.push(path);
        }
    }
    out.sort_by(|a, b| {
        a.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .cmp(
                &b.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
            )
    });
    ensure!(!out.is_empty(), "Không tìm thấy file PDF trong thư mục đã chọn");
    ensure!(out.len() <= 100, "Thư mục có quá 100 PDF mỗi lượt");
    Ok(out)
}
pub(crate) fn disambiguate_batch_names(items: &mut [Value]) {
    use std::collections::HashSet;
    let mut used: HashSet<(String, String)> = HashSet::new();
    for item in items.iter_mut() {
        let Some(name) = item["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned) else {
            continue;
        };
        let dir_key = item["path"]
            .as_str()
            .and_then(|p| std::path::Path::new(p).parent())
            .map(|p| p.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if used.insert((dir_key.clone(), name.to_ascii_lowercase())) {
            continue;
        }
        let stem = name.strip_suffix(".pdf").unwrap_or(&name);
        let mut idx = 2usize;
        let mut candidate = format!("{stem}-{idx}.pdf");
        while !used.insert((dir_key.clone(), candidate.to_ascii_lowercase())) {
            idx += 1;
            candidate = format!("{stem}-{idx}.pdf");
        }
        item["name"] = json!(candidate);
        let note = format!("Trùng tên trong cùng thư mục; đã thêm hậu tố -{idx}.");
        let prev = item["warning"].as_str().unwrap_or("").trim();
        item["warning"] = if prev.is_empty() {
            json!(note)
        } else {
            json!(format!("{prev} {note}"))
        };
    }
}
fn build_micro_plan_from_text(
    templates: &crate::record_templates::Settings,
    raw_text: &str,
    table_text: &str,
) -> Result<Option<crate::record_templates::Plan>> {
    let mut plan = crate::record_templates::pdf(templates, raw_text, table_text)?;
    if plan.is_none() {
        if let Some(fallback_tpl) = templates.templates.first() {
            if let Some(pdf_cfg) = &fallback_tpl.pdf {
                let fields = crate::record_templates::extract_pdf_fields(raw_text, pdf_cfg);
                let codes_found = crate::record_templates::extract_codes(
                    raw_text,
                    &fallback_tpl.code_pattern,
                    fallback_tpl.uppercase_codes,
                )?;
                let name = crate::record_templates::filename_with_fields(
                    fallback_tpl,
                    &codes_found,
                    &[],
                    &fields,
                );
                plan = Some(crate::record_templates::Plan {
                    codes: codes_found,
                    elements: vec![],
                    fields,
                    range: String::new(),
                    name: name.as_ref().cloned().unwrap_or_default(),
                    warning: name.err().map(|e| e.to_string()).unwrap_or_default(),
                    template: fallback_tpl.clone(),
                });
            }
        }
    }
    Ok(plan)
}

pub(crate) fn process_rename_file(
    path: &std::path::Path,
    body: &Value,
    effective_templates: &crate::record_templates::Settings,
    micro_only: bool,
    token: &crate::scan_task::Cancellation,
) -> Result<Value> {
    ensure!(!token.is_cancelled(), "Đã hủy đọc PDF");
    ensure!(
        path.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf")),
        "Chọn file PDF"
    );
    if micro_only {
        let source_fingerprint = crate::version_store::hash_file(path)?.1;
        let raw_text = native_pdf::text_pages_cancelled(path, Some(1), token)
            .map_err(anyhow::Error::msg)?
            .join("\n");
        let is_scanned = raw_text.trim().is_empty();
        let mut effective_text = raw_text;
        let mut plan = if is_scanned {
            None
        } else {
            build_micro_plan_from_text(effective_templates, &effective_text, &effective_text)?
        };
        let mut regions = crate::micro_regions::Regions::default();
        let mut date_png = None;
        let mut column_codes = Vec::new();
        let mut read_date = None;
        let mut ocr_info = None;
        let mut used_ocr = false;
        let mut ocr_error = None;
        if plan.as_ref().is_none_or(|p| p.name.is_empty()) {
            used_ocr = true;
            // Custom templates may depend on sample codes in the body of the page.
            let header_template = match effective_templates.templates.as_slice() {
                [t] if t.id == "micro_iso" && t.filename_template == "{mode}-{analyte}-{unit}-{method}-{date}.pdf"
                    && is_scanned && body["forceRefresh"] != true => t.pdf.as_ref(),
                _ => None,
            };
            match crate::local_ocr::text_page_refresh(
                path, &source_fingerprint, body["forceRefresh"] == true, header_template, token
            ) {
                Ok(page) => {
                    effective_text = if effective_text.trim().is_empty() {
                        page.text
                    } else {
                        format!("{}\n{}", page.text, effective_text)
                    };
                    regions = page.regions;
                    date_png = page.date_png;
                    read_date = page.date;
                    column_codes = page.printed_codes;
                    ocr_info = Some(json!({"engine":"RapidOCR", "cacheHit":page.cache_hit, "headerOnly":page.header_only,
                        "printedCodes":column_codes,"penSamples":page.pen_samples}));
                }
                Err(_) => {
                    token.check().map_err(anyhow::Error::msg)?;
                    match crate::record_intelligence::ocr_text(path, 1, token) {
                        Ok(text) => {
                            effective_text = if effective_text.trim().is_empty() {
                                text
                            } else {
                                format!("{text}\n{effective_text}")
                            }
                        }
                        Err(error) => {
                            token.check().map_err(anyhow::Error::msg)?;
                            ocr_error = Some(error.to_string());
                        }
                    }
                    ocr_info = Some(json!({"engine":"Tesseract", "cacheHit":false}));
                }
            }
            effective_text = crate::local_ocr::micro_header(&effective_text);
            plan =
                build_micro_plan_from_text(effective_templates, &effective_text, &effective_text)?;
            if let Some(plan) = &mut plan {
                if plan.template.code_pattern == crate::record_templates::CODE_PATTERN
                    && !plan.template.filename_template.contains("{codes}") {
                    for code in column_codes {
                        if !plan.codes.contains(&code) { plan.codes.push(code); }
                    }
                }
                plan.fields.date = read_date
                    .as_ref()
                    .map(|d| d.date.clone())
                    .unwrap_or_default();
                // Preserve the template's configured output date format.
                if let Some(pdf) = plan.template.pdf.as_ref() {
                    plan.fields.date = crate::record_templates::normalize_date(
                        &plan.fields.date,
                        &pdf.date_format,
                    );
                }
                let name = crate::record_templates::filename_with_fields(
                    &plan.template,
                    &plan.codes,
                    &plan.elements,
                    &plan.fields,
                );
                plan.name = name.as_ref().cloned().unwrap_or_default();
                plan.warning = name.err().map(|e| e.to_string()).unwrap_or_default();
                if let Some(date) = &read_date {
                    if date.requires_review {
                        plan.warning =
                            "Ngày OCR chưa chắc chắn: đối chiếu ảnh trước khi chọn đổi tên.".into();
                    }
                }
            }
        }

        let mut item = plan
            .as_ref()
            .map(crate::record_templates::metadata)
            .unwrap_or_else(|| {
                json!({"name":null,"codes":codes(&effective_text),"elements":[],"kind":"custom","templateReady":false,"codePattern":crate::record_templates::CODE_PATTERN,"uppercaseCodes":true,"warning":"Chưa nhận diện được mẫu hồ sơ; kiểm tra thông tin hoặc chọn mẫu."})
            });
        item["path"] = json!(path);
        item["oldName"] = json!(path.file_name().unwrap_or_default().to_string_lossy());
        ensure!(
            crate::version_store::hash_file(path)?.1 == source_fingerprint,
            "PDF đã thay đổi khi đang đọc"
        );
        item["sourceFingerprint"] = json!(source_fingerprint);
        item["requiresReview"] = json!(
            used_ocr
                && (item["templateReady"] != true
                    || read_date.as_ref().is_some_and(|d| d.requires_review))
        );
        item["dateNeedsReview"] =
            json!(used_ocr && read_date.as_ref().is_none_or(|d| d.requires_review));
        item["nameSource"] = json!(if used_ocr { "local-ocr" } else { "local" });
        item["scanned"] = json!(is_scanned);
        if let Some(png) = &date_png {
            item["datePreview"] = json!(format!("data:image/png;base64,{}", STANDARD.encode(png)));
        }
        if let Some(date) = &read_date {
            item["dateConfidence"] = json!(date.confidence);
        }
        if let Some(info) = ocr_info {
            item["ocrInfo"] = info;
        }
        if let Some(error) = ocr_error {
            item["aiNote"] = json!(error);
        }
        crate::micro_repair::supplement(body, path, &mut item, &regions, token)?;
        ensure!(
            crate::version_store::hash_file(path)?.1 == source_fingerprint,
            "PDF đã thay đổi khi đang đọc"
        );
        return Ok(item);
    }

    let text = native_pdf::table_lines(path, token).map_err(anyhow::Error::msg)?;
    let mut raw_text = native_pdf::text_pages_cancelled(path, Some(20), token)
        .map_err(anyhow::Error::msg)?
        .join("\n");
    let is_scanned = raw_text.trim().is_empty();
    if is_scanned {
        raw_text = crate::record_intelligence::ocr_text(path, 3, token)?;
    }
    let plan = crate::record_templates::pdf(effective_templates, &raw_text, &text)?;
    let mut item = plan
        .as_ref()
        .map(crate::record_templates::metadata)
        .unwrap_or_else(|| {
            json!({"name":null,"codes":codes(&raw_text),"elements":[],"kind":"custom","templateReady":false,"codePattern":crate::record_templates::CODE_PATTERN,"uppercaseCodes":true,"warning":"Chưa nhận diện được mẫu hồ sơ; có thể dùng Gemini hoặc nhập tên."})
        });
    item["path"] = json!(path);
    item["oldName"] = json!(path.file_name().unwrap_or_default().to_string_lossy());
    item["nameSource"] = json!("local");
    item["scanned"] = json!(is_scanned);
    crate::record_intelligence::pdf_name(body, path, &raw_text, &mut item, token)?;
    Ok(item)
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
        let micro_only = body["microOnly"] == true;
        let effective_templates = if micro_only {
            let mut filtered: Vec<_> = templates
                .templates
                .iter()
                .filter(|t| t.enabled && t.pdf.as_ref().is_some_and(|p| p.extract_fields))
                .cloned()
                .collect();
            if filtered.is_empty() {
                filtered = crate::record_templates::defaults()
                    .templates
                    .into_iter()
                    .filter(|t| t.enabled && t.pdf.as_ref().is_some_and(|p| p.extract_fields))
                    .collect();
            }
            crate::record_templates::Settings {
                schema_version: templates.schema_version,
                templates: filtered,
            }
        } else {
            templates.clone()
        };
        let path_list: Vec<PathBuf> = if let Some(arr) = body["files"].as_array().filter(|a| !a.is_empty()) {
            ensure!(arr.len() <= 100, "Tối đa 100 PDF mỗi lượt");
            arr.iter()
                .map(|p| {
                    p.as_str()
                        .context("Đường dẫn PDF không hợp lệ")
                        .map(PathBuf::from)
                })
                .collect::<Result<Vec<_>>>()?
        } else if let Some(folder) = body["folder"].as_str().filter(|s| !s.trim().is_empty()) {
            collect_folder_pdfs(std::path::Path::new(folder))?
        } else {
            anyhow::bail!("Chọn PDF hoặc thư mục cần xử lý");
        };

        let total = path_list.len();
        let mut items = if micro_only && total > 1 {
            use std::sync::atomic::{AtomicUsize, Ordering};
            let next_idx = AtomicUsize::new(0);
            let done_count = AtomicUsize::new(0);
            let slots: parking_lot::Mutex<Vec<Option<Value>>> =
                parking_lot::Mutex::new(vec![None; total]);
            let first_err: parking_lot::Mutex<Option<anyhow::Error>> =
                parking_lot::Mutex::new(None);
            let workers = total.min(3);

            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| loop {
                        if job.token.is_cancelled() || first_err.lock().is_some() {
                            break;
                        }
                        let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                        if idx >= total {
                            break;
                        }
                        match process_rename_file(
                            &path_list[idx],
                            body,
                            &effective_templates,
                            true,
                            &job.token,
                        ) {
                            Ok(item) => {
                                {
                                    let mut guard = slots.lock();
                                    guard[idx] = Some(item.clone());
                                }
                                let done = done_count.fetch_add(1, Ordering::AcqRel) + 1;
                                job.event(json!({"kind":"append","items":[item]}));
                                job.progress(json!({
                                    "completed": done,
                                    "total": total,
                                    "label": format!("Đang đọc phiếu Vi sinh ({done}/{total})…")
                                }));
                            }
                            Err(err) => {
                                let mut guard = first_err.lock();
                                if guard.is_none() {
                                    *guard = Some(err);
                                }
                                break;
                            }
                        }
                    });
                }
            });

            if let Some(err) = first_err.into_inner() {
                return Err(err);
            }
            slots.into_inner().into_iter().flatten().collect::<Vec<_>>()
        } else {
            let mut seq = Vec::with_capacity(total);
            for (i, path) in path_list.iter().enumerate() {
                let item = process_rename_file(
                    path,
                    body,
                    &effective_templates,
                    micro_only,
                    &job.token,
                )?;
                seq.push(item.clone());
                job.event(json!({"kind":"append","items":[item]}));
                job.progress(json!({
                    "completed": i + 1,
                    "total": total,
                    "label": if micro_only {
                        format!("Đang đọc phiếu Vi sinh ({}/{})…", i + 1, total)
                    } else {
                        "Đang đọc biên bản PDF".into()
                    }
                }));
            }
            seq
        };
        disambiguate_batch_names(&mut items);
        return Ok(json!({"ok":true,"items":items}));
    }
    if body["operation"] == "export-batch" {
        let raw_items = body["items"].as_array().context("Thiếu danh sách Excel cần xuất")?;
        ensure!(!raw_items.is_empty() && raw_items.len() <= 50, "Xuất lô hỗ trợ 1–50 file Excel");
        let batch_id = format!("batch-{}", uuid::Uuid::new_v4());
        let batch_dir = record_cache_root().join(&batch_id);
        fs::create_dir_all(&batch_dir)?;

        struct PreparedBatchItem {
            id: String,
            dir: PathBuf,
            path: String,
            sheet: String,
            range: String,
            plan: Value,
        }
        let mut prepared: Vec<PreparedBatchItem> = Vec::new();
        let mut early_errors: Vec<Value> = Vec::new();

        for item in raw_items {
            ensure!(!job.token.is_cancelled(), "Đã hủy xuất Excel");
            let raw_path = item["path"].as_str().unwrap_or("");
            let path = PathBuf::from(raw_path);
            let item_sheet = item["sheet"].as_str().unwrap_or("");
            let req = json!({
                "path": raw_path,
                "sheet": item_sheet,
                "range": item["range"],
                "fingerprint": item["fingerprint"]
            });
            let plan = workbook(&req);
            if plan["ok"] != true {
                early_errors.push(json!({"ok":false,"path":raw_path,"error":plan["error"].as_str().unwrap_or("Không đọc được Excel")}));
                continue;
            }
            if item["fingerprint"].as_str().is_none() || item["fingerprint"] != plan["fingerprint"] {
                early_errors.push(json!({"ok":false,"path":raw_path,"error":"File Excel đã thay đổi. Bỏ file khỏi danh sách và thêm lại để kiểm tra tên mới"}));
                continue;
            }
            let effective_sheet = if !item_sheet.trim().is_empty() {
                item_sheet
            } else {
                plan["sheet"].as_str().unwrap_or("")
            };
            let range = match crate::workbook_layout::normalize(
                item["range"].as_str().unwrap_or(""),
                effective_sheet,
            ) {
                Ok(r) => r,
                Err(e) => {
                    early_errors.push(json!({"ok":false,"path":raw_path,"error":format!("{e:#}")}));
                    continue;
                }
            };
            let id = uuid::Uuid::new_v4().to_string();
            let dir = directory(&id)?;
            fs::create_dir_all(&dir)?;
            if let Err(e) = crate::workbook_snapshot::create(&path, &dir.join("source.xlsx")) {
                let _ = fs::remove_dir_all(&dir);
                early_errors.push(json!({"ok":false,"path":raw_path,"error":format!("{e:#}")}));
                continue;
            }
            if Some(crate::version_store::hash_file(&path)?.1.as_str()) != item["fingerprint"].as_str() {
                let _ = fs::remove_dir_all(&dir);
                early_errors.push(json!({"ok":false,"path":raw_path,"error":"File Excel đã thay đổi trong khi tạo PDF"}));
                continue;
            }
            prepared.push(PreparedBatchItem {
                id,
                dir,
                path: raw_path.to_string(),
                sheet: effective_sheet.to_string(),
                range,
                plan,
            });
        }

        if prepared.is_empty() {
            let _ = fs::remove_dir_all(&batch_dir);
            return Ok(json!({"ok":true,"items":early_errors}));
        }

        let plan_items: Vec<Value> = prepared
            .iter()
            .map(|p| json!({"dir":p.dir,"sheet":p.sheet,"range":p.range}))
            .collect();
        fs::write(batch_dir.join("plan.json"), serde_json::to_vec(&json!({"items":plan_items}))?)?;
        job.progress(json!({"completed":0,"total":prepared.len(),"label":format!("Đang mở 1 phiên Excel xuất {} file PDF…", prepared.len())}));

        let timeout_secs = (120 + (prepared.len() as u64) * 30).min(600);
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--record-export-worker")
            .arg(batch_dir.join("plan.json"))
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        let started = Instant::now();
        let mut aborted = false;
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if job.token.is_cancelled() || started.elapsed() > Duration::from_secs(timeout_secs) {
                aborted = true;
                let _ = fs::write(batch_dir.join("cancel"), b"1");
                let deadline = Instant::now() + Duration::from_secs(15);
                while !batch_dir.join("excel.pid").exists()
                    && child.try_wait()?.is_none()
                    && Instant::now() < deadline
                {
                    std::thread::sleep(Duration::from_millis(80));
                }
                let _ = child.kill();
                let _ = child.wait();
                if let Ok(pid) = fs::read_to_string(batch_dir.join("excel.pid")) {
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
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        if aborted {
            for p in &prepared {
                let _ = fs::remove_dir_all(&p.dir);
            }
            let _ = fs::remove_dir_all(&batch_dir);
            anyhow::bail!("Đã dừng xuất lô Excel (hủy hoặc quá thời gian chờ).");
        }

        let mut results = early_errors;
        for (idx, p) in prepared.iter().enumerate() {
            let wres: Result<Value> = (|| {
                let worker: Value = serde_json::from_slice(
                    &fs::read(p.dir.join("result.json")).context("Excel chưa trả kết quả")?,
                )?;
                ensure!(
                    worker["ok"] == true,
                    "{}",
                    worker["error"].as_str().unwrap_or("Không xuất được PDF")
                );
                let pages = native_pdf::text_pages_cancelled(&p.dir.join("preview.pdf"), None, &job.token)
                    .map_err(anyhow::Error::msg)?;
                ensure!(
                    !pages.is_empty() && pages.len() <= 50,
                    "Vùng in tạo quá 50 trang. Chọn vùng in hẹp hơn"
                );
                Ok(json!({
                    "ok": true,
                    "path": p.path,
                    "id": p.id,
                    "preview": p.dir.join("preview.pdf"),
                    "pages": pages.len(),
                    "name": p.plan["name"],
                    "warning": p.plan["warning"]
                }))
            })();
            for tmp in ["source.xlsx", "result.json"] {
                let _ = fs::remove_file(p.dir.join(tmp));
            }
            match wres {
                Ok(v) => results.push(v),
                Err(e) => {
                    let _ = fs::remove_file(p.dir.join("preview.pdf"));
                    results.push(json!({"ok":false,"path":p.path,"error":format!("{e:#}")}));
                }
            }
            job.progress(json!({"completed":idx+1,"total":prepared.len(),"label":"Đang đọc trang PDF đã xuất…"}));
        }
        let _ = fs::remove_dir_all(&batch_dir);
        return Ok(json!({"ok":true,"items":results}));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires TENTAMUS_MICRO_CASES and bundled native OCR resources"]
    fn micro_embedded_reads_user_cases() {
        let cases: Value = serde_json::from_slice(
            &fs::read(std::env::var("TENTAMUS_MICRO_CASES").unwrap()).unwrap(),
        )
        .unwrap();
        let mut templates = crate::record_templates::defaults();
        templates
            .templates
            .retain(|t| t.pdf.as_ref().is_some_and(|p| p.extract_fields));
        for case in cases.as_array().unwrap() {
            let path = std::path::Path::new(case["path"].as_str().unwrap());
            let started = Instant::now();
            let mut item = process_rename_file(
                path, &json!({"microOnly":true,"useGemini":false}), &templates, true, &Default::default()
            ).unwrap();
            if let (Some(printed),Some(pen)) = (case["printed"].as_array(),case["handwritten"].as_array()) {
                assert_eq!(item["ocrInfo"]["printedCodes"], case["printed"]);
                let suggestions: Vec<_> = item["ocrInfo"]["penSamples"].as_array().unwrap().iter()
                    .map(|entry| {
                        assert!(entry["preview"].as_str().unwrap().starts_with("data:image/png;base64,"));
                        entry["suggestion"].clone()
                    }).collect();
                assert_eq!(&suggestions, pen);
                assert_eq!(item["codes"], case["printed"], "Never mix pen suggestions into verified codes");
                println!("case={} printed={} pen={} headerOnly={}",case["label"], printed.len(),pen.len(),item["ocrInfo"]["headerOnly"]);
            }
            let original_ocr = item["ocrInfo"].clone();
            assert_eq!(item["nameSource"], "local-ocr", "{item}");
            assert_eq!(item["name"], case["expected"], "Automatic date and printed fields: {item}");
            assert!(!item["fields"]["date"].as_str().unwrap_or("").is_empty());
            assert!(item["datePreview"].as_str().unwrap().starts_with("data:image/png;base64,"));
            println!("{} | {} | automatic date | review={} confidence={} | {} ms", case["label"], item["name"], item["requiresReview"], item["dateConfidence"], started.elapsed().as_millis());
            let cached_at = Instant::now();
            item = process_rename_file(
                path,
                &json!({"microOnly":true,"useGemini":false}),
                &templates,
                true,
                &Default::default(),
            )
            .unwrap();
            assert_eq!(item["ocrInfo"]["cacheHit"], true);
            for key in ["penSamples", "printedCodes"] {
                assert_eq!(item["ocrInfo"][key],original_ocr[key]);
            }
            println!(
                "{} cached {} ms",
                case["label"],
                cached_at.elapsed().as_millis()
            );
        }
    }

    #[test]
    fn microbiology_scan_requires_test_date_confirmation() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/micro-rename-scan.pdf");
        let mut templates = crate::record_templates::defaults();
        templates
            .templates
            .retain(|t| t.pdf.as_ref().is_some_and(|p| p.extract_fields));
        let item = process_rename_file(
            &path,
            &json!({"microOnly":true,"useGemini":false}),
            &templates,
            true,
            &Default::default(),
        )
        .unwrap();
        assert_eq!(item["scanned"], true);
        assert_eq!(item["fields"]["date"], "");
        assert_eq!(item["requiresReview"], true);
        assert!(item["name"].as_str().unwrap_or("").is_empty());
    }

    #[test]
    fn record_cache_prune_and_stats_work() {
        let root = std::env::temp_dir().join(format!("tentamus-rc-test-{}", uuid::Uuid::new_v4()));
        let d1 = root.join("item-1");
        fs::create_dir_all(&d1).unwrap();
        fs::write(d1.join("preview.pdf"), vec![b'a'; 128 * 1024]).unwrap();
        let (cnt, mb) = record_cache_stats_in(&root);
        assert_eq!(cnt, 1);
        assert!((mb - 0.1).abs() < 0.05);
        // Fresh directory is not pruned for max_age_days = 7
        assert_eq!(prune_record_cache_in(&root, 7), 0);
        assert_eq!(record_cache_stats_in(&root).0, 1);
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn batch_disambiguates_duplicate_names_in_same_directory() {
        let mut items = vec![
            json!({"path": r"C:\lab\a.pdf", "name": "DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf", "warning": ""}),
            json!({"path": r"C:\lab\b.pdf", "name": "DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf", "warning": ""}),
            json!({"path": r"C:\other\c.pdf", "name": "DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf", "warning": ""}),
        ];
        disambiguate_batch_names(&mut items);
        assert_eq!(items[0]["name"], "DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf");
        assert_eq!(items[1]["name"], "DL-Coliforms-MPN-ISO 4831-2006-01122026-2.pdf");
        assert_eq!(items[2]["name"], "DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf");
    }
    #[test]
    fn folder_pdf_collection_filters_sorts_and_rejects_empty() {
        let dir = std::env::temp_dir().join(format!("tentamus-micro-dir-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        assert!(collect_folder_pdfs(&dir).is_err());
        fs::write(dir.join("note.txt"), b"x").unwrap();
        assert!(collect_folder_pdfs(&dir).is_err());
        fs::write(dir.join("b.PDF"), b"%PDF-").unwrap();
        fs::write(dir.join("a.pdf"), b"%PDF-").unwrap();
        let list = collect_folder_pdfs(&dir).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].file_name().unwrap().to_str().unwrap(), "a.pdf");
        assert_eq!(list[1].file_name().unwrap().to_str().unwrap(), "b.PDF");
        let _ = fs::remove_dir_all(&dir);
    }
}
