//! Rust implementation of the v13 localhost rename API.
use crate::{
    app_log,
    native_pdf,
    ocr_provider::{GeminiOcr, VisionOcr},
    rename_rules::{self, Fields, Rules},
    scan_jobs::{Job, Jobs},
    scan_task::Cancellation,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use parking_lot::Mutex;
use serde_json::{json, Value};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, OnceLock,
    },
    time::UNIX_EPOCH,
};

static CACHE_LOCK: Mutex<()> = Mutex::new(());
pub(crate) fn rules_path() -> PathBuf {
    native_pdf::resources().join("rules.json")
}
pub(crate) fn load_rules() -> Result<Rules, String> {
    let path = rules_path();
    if !path.exists() {
        return Rules::from_value(&json!({}));
    }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let value: Value =
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
            .map_err(|e| format!("Không đọc được rules.json: {e}"))?;
    Rules::from_value(&value)
}
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        use std::io::Write;
        let mut file = fs::File::create(&temp).map_err(|e| e.to_string())?;
        file.write_all(&serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub fn request(body: &Value) -> Value {
    handle(body, None).unwrap_or_else(|error| json!({"ok":false,"error":error}))
}
fn handle(body: &Value, job: Option<&Arc<Job>>) -> Result<Value, String> {
    match body["action"].as_str().unwrap_or("scan") {
        "rules" => {
            return Ok(
                json!({"ok":true,"rules":load_rules()?,"path":rules_path().to_string_lossy()}),
            )
        }
        "saveRules" => {
            let rules = Rules::from_value(&body["rules"])?;
            let bytes = serde_json::to_vec_pretty(&rules).map_err(|e| e.to_string())?;
            crate::config::save_bundle(&crate::config::config_path(), &[], Some((&rules_path(), &bytes)))?;
            app_log::event("INFO", "pdf_rules_saved", json!({"provider":rules.ocr_provider}));
            return Ok(json!({"ok":true,"rules":rules}));
        }
        "preview" => {
            let path = pdf_path(body["path"].as_str().ok_or("Thiếu đường dẫn PDF.")?)?;
            let local = local_pdf(&path)?.0;
            let page = body["page"].as_i64().unwrap_or(0).max(0) as usize;
            let zoom = body["zoom"].as_f64().unwrap_or(1.25).clamp(0.5, 3.0);
            let width = body["fitWidth"].as_f64().unwrap_or(0.0).clamp(0.0, 60000.0);
            let rendered = native_pdf::render_page(&local, page, zoom, width, 1.0)?;
            return Ok(
                json!({"ok":true,"page":rendered.page,"pageCount":rendered.count,"image":format!("data:image/png;base64,{}",STANDARD.encode(rendered.png))}),
            );
        }
        "scan" | "rebuild" => (),
        _ => return Err("Chức năng PDF không hợp lệ.".into()),
    }
    let rules = load_rules()?.effective(body)?;
    if body["action"] == "rebuild" {
        let item = &body["item"];
        let path = pdf_path(item["path"].as_str().ok_or("Thiếu đường dẫn PDF.")?)?;
        let mut fields = Fields::new();
        for (key, name) in [
            ("document_no", "documentNo"),
            ("company", "companyFull"),
            ("vehicle_no", "vehicleNo"),
            ("customer_sample_code", "customerSampleCode"),
            ("date", "date"),
            ("tax_code", "taxCode"),
        ] {
            fields.insert(key.into(), item[name].as_str().unwrap_or("").to_string());
        }
        let name = if body["rebuildName"] == false {
            item["newName"]
                .as_str()
                .ok_or("Thiếu tên mới.")?
                .to_string()
        } else {
            rename_rules::build_name(&path, &fields, &rules)?
        };
        let (name, status) = rename_rules::unique_target(&path, &name)?;
        return Ok(
            json!({"ok":true,"newName":name,"status":status,"companyShort":rename_rules::shorten_company(&fields["company"],&rules),"note":if status=="conflict" {"Tên đích đã tồn tại."} else {"Đã áp dụng sửa"}}),
        );
    }
    let token = job.map(|j| j.token.clone()).unwrap_or_default();
    let mut items = scan_inputs(body, &rules, job, &token)?;
    let mut targets: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let target = Path::new(item["path"].as_str().unwrap())
            .with_file_name(item["newName"].as_str().unwrap())
            .to_string_lossy()
            .to_lowercase();
        targets.entry(target).or_default().push(index);
    }
    for indices in targets.values().filter(|v| v.len() > 1) {
        for &index in indices {
            items[index]["status"] = json!("check");
            items[index]["note"] = json!("Trùng tên đích với file khác trong danh sách.");
        }
    }
    let ready = items.iter().filter(|i| i["status"] == "ready").count();
    let unchanged = items.iter().filter(|i| i["status"] == "unchanged").count();
    Ok(
        json!({"ok":true,"total":items.len(),"ready":ready,"unchanged":unchanged,"check":items.len()-ready-unchanged,"items":items}),
    )
}
fn pdf_path(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if !path.is_file()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return Err(format!("Không tìm thấy file PDF: {value}"));
    }
    let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let text = path.to_string_lossy();
    Ok(if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(local) = text.strip_prefix(r"\\?\") {
        PathBuf::from(local)
    } else {
        path
    })
}
fn scan_inputs(
    body: &Value,
    rules: &Rules,
    job: Option<&Arc<Job>>,
    token: &Cancellation,
) -> Result<Vec<Value>, String> {
    token.check()?;
    let (sender, receiver) = std::sync::mpsc::channel::<PathBuf>();
    let receiver = Mutex::new(receiver);
    let results = Mutex::new(HashMap::<PathBuf, Value>::new());
    let completed = AtomicUsize::new(0);
    let discovered = AtomicUsize::new(0);
    let cloud = GeminiOcr::configured(rules.gemini_timeout_secs);
    let mut paths = vec![];
    std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..rules.scan_workers.clamp(1, 8) {
            let cloud = &cloud;
            let (receiver, results, completed, discovered) =
                (&receiver, &results, &completed, &discovered);
            scope.spawn(move|| {
                let _io=token.io_guard();
                loop {
                    if token.is_cancelled(){break;}
                    let Ok(path)=receiver.lock().recv() else {break;};
                    if token.is_cancelled(){break;}
                    let item=process_pdf_using(&path,rules,token,cloud).unwrap_or_else(|error|json!({"path":path.to_string_lossy(),"oldName":path.file_name().unwrap_or_default().to_string_lossy(),"newName":path.file_name().unwrap_or_default().to_string_lossy(),"status":"check","note":error}));
                    if token.is_cancelled(){break;}
                    results.lock().insert(path.clone(),item.clone());
                    let count=completed.fetch_add(1,Ordering::AcqRel)+1;
                    if let Some(job)=job {job.event(json!({"kind":"patch","item":item}));job.progress(json!({"completed":count,"total":discovered.load(Ordering::Acquire),"label":format!("Đã đọc {count}/{} PDF",discovered.load(Ordering::Acquire))}));}
                }
            });
        }
        let mut seen = HashSet::new();
        let mut accept = |batch: Vec<PathBuf>| {
            let batch: Vec<_> = batch
                .into_iter()
                .filter(|p| seen.insert(p.to_string_lossy().to_lowercase()))
                .collect();
            discovered.fetch_add(batch.len(), Ordering::AcqRel);
            if let Some(job) = job {
                let pending:Vec<_>=batch.iter().map(|path|json!({"path":path.to_string_lossy(),"oldName":path.file_name().unwrap_or_default().to_string_lossy(),"newName":path.file_name().unwrap_or_default().to_string_lossy(),"status":"pending","note":"Đang chờ đọc PDF…"})).collect();
                if !pending.is_empty() {
                    job.event(json!({"kind":"append","items":pending}));
                }
                job.progress(json!({"completed":completed.load(Ordering::Acquire),"total":discovered.load(Ordering::Acquire),"label":format!("Đã tìm thấy {} PDF…",discovered.load(Ordering::Acquire))}));
            }
            for path in batch {
                if token.is_cancelled() {
                    break;
                }
                paths.push(path.clone());
                let _ = sender.send(path);
            }
        };
        let discovery = (|| {
            if let Some(files) = body["files"].as_array().filter(|v| !v.is_empty()) {
                for chunk in files.chunks(128) {
                    token.check()?;
                    let batch = chunk
                        .iter()
                        .map(|f| pdf_path(f.as_str().unwrap_or("")))
                        .collect::<Result<Vec<_>, _>>()?;
                    accept(batch);
                }
            } else {
                let folder = body["folder"]
                    .as_str()
                    .filter(|v| !v.trim().is_empty())
                    .ok_or("Chưa chọn thư mục hoặc file PDF.")?;
                let folder = std::path::absolute(folder).map_err(|e| e.to_string())?;
                crate::folder_scan::walk(
                    &folder,
                    body["recursive"].as_bool().unwrap_or(false),
                    token,
                    &mut |batch| {
                        accept(
                            batch
                                .into_iter()
                                .filter(|(_, e)| e.name.to_ascii_lowercase().ends_with(".pdf"))
                                .map(|(path, _)| path)
                                .collect(),
                        );
                    },
                )?;
            }
            Ok::<_, String>(())
        })();
        drop(accept);
        drop(sender);
        discovery
    })?;
    token.check()?;
    if !body["files"].as_array().is_some_and(|v| !v.is_empty()) {
        paths.sort();
    }
    let mut results = results.into_inner();
    paths
        .into_iter()
        .map(|path| {
            results
                .remove(&path)
                .ok_or_else(|| "Thiếu kết quả đọc PDF. Hãy quét lại.".into())
        })
        .collect()
}
static SCAN_JOBS: OnceLock<Jobs> = OnceLock::new();
pub fn has_active() -> bool { scan_jobs().has_active() }
fn scan_jobs() -> &'static Jobs {
    SCAN_JOBS.get_or_init(Jobs::default)
}
pub fn start_scan(body: Value) -> Value {
    let job = match scan_jobs().begin(&body) {
        Ok(j) => j,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    let id = job.id.clone();
    app_log::event("INFO", "pdf_scan_started", json!({"jobId":id}));
    std::thread::spawn(move || {
        let started=std::time::Instant::now();
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(&body, Some(&job))))
                .unwrap_or_else(|_| Err("Không xử lý được lượt quét PDF. Hãy thử lại.".into()))
                .unwrap_or_else(
                    |error| json!({"ok":false,"error":error,"cancelled":job.token.is_cancelled()}),
                );
        app_log::event(if job.token.is_cancelled(){"INFO"}else if result["ok"]==true{"INFO"}else{"ERROR"},"pdf_scan_finished",json!({"jobId":job.id,"cancelled":job.token.is_cancelled(),"ok":result["ok"],"total":result["total"],"ready":result["ready"],"check":result["check"],"elapsedMs":started.elapsed().as_millis()}));
        job.finish(result);
    });
    json!({"ok":true,"jobId":id})
}
#[cfg(test)]
pub fn scan_status(id: &str) -> Value {
    scan_jobs().status(id, None)
}
pub fn scan_status_cursor(id: &str, cursor: Option<usize>) -> Value {
    scan_jobs().status(id, cursor)
}
pub fn cancel_scan(body: &Value) -> Value {
    app_log::event("INFO","pdf_scan_cancel_requested",json!({"generation":body["generation"]}));
    scan_jobs().cancel(body)
}

fn signature(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    Ok(format!(
        "{}|{}|{}",
        path.to_string_lossy().to_lowercase(),
        meta.len(),
        meta.modified()
            .map_err(|e| e.to_string())?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}
fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
fn cache_dir() -> PathBuf {
    #[cfg(test)]
    {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/native/cache")
    }
    #[cfg(not(test))]
    {
        crate::config::base_dir().join("pdf_rename_cache")
    }
}
pub fn cache_stats() -> (usize, f64) {
    let mut count=0;let mut bytes=0;
    if let Ok(entries)=fs::read_dir(cache_dir()) {
        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|e|e=="json") {if let Ok(metadata)=entry.metadata(){count+=1;bytes+=metadata.len();}}
        }
    }
    (count,bytes as f64/1024.0)
}
pub fn clear_ocr_cache() -> (usize,usize) {
    let mut removed=0;let mut failed=0;
    if let Ok(entries)=fs::read_dir(cache_dir()) {
        for entry in entries.flatten() {
            let path=entry.path();
            if path.extension().is_some_and(|e|e=="json") && path.file_stem().is_some_and(|s|s.to_string_lossy().len()==64 && s.to_string_lossy().chars().all(|c|c.is_ascii_hexdigit())) {
                if fs::remove_file(path).is_ok(){removed+=1;}else{failed+=1;}
            }
        }
    }
    app_log::event("INFO","pdf_ocr_cache_cleared",json!({"removed":removed,"failed":failed}));
    (removed,failed)
}
fn local_pdf(path: &Path) -> Result<(PathBuf, String), String> {
    local_pdf_cancelled(path, &Cancellation::default())
}
fn local_pdf_cancelled(path: &Path, token: &Cancellation) -> Result<(PathBuf, String), String> {
    let _guard = loop {
        token.check()?;
        if let Some(guard) = CACHE_LOCK.try_lock_for(std::time::Duration::from_millis(40)) {
            break guard;
        }
    };
    let dir = cache_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let key = digest(&signature(path)?);
    let local = dir.join(format!("{key}.pdf"));
    if !local.is_file() {
        let temp = dir.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            token.copy(path, &temp)?;
            if digest(&signature(path)?) != key {
                return Err("PDF đang thay đổi. Hãy quét lại sau khi ghi file xong.".into());
            }
            fs::rename(&temp, &local).map_err(|e| e.to_string())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result?;
    }
    Ok((local, key))
}
#[derive(Serialize, Deserialize)]
struct Extraction {
    text: String,
    source: String,
    #[serde(default)] models: Vec<String>,
    #[serde(default)] fallback_reasons: Vec<String>,
    #[serde(default)] uncertain: bool,
    #[serde(skip)] cached: bool,
}
fn missing_required(fields: &Fields, rules: &Rules) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if fields.get("document_no").is_none_or(|v| v.is_empty()) { missing.push("số báo cáo"); }
    if fields.get("company").is_none_or(|v| v.is_empty()) { missing.push("tên khách hàng"); }
    if rules.profile == "customer_sample" && fields.get("customer_sample_code").is_none_or(|v| v.is_empty()) { missing.push("mã TFR"); }
    missing
}
fn extract_text(
    path: &Path,
    rules: &Rules,
    token: &Cancellation,
    cloud: &dyn VisionOcr,
    diagnostic_id: &str,
) -> Result<Extraction, String> {
    let (local, key) = local_pdf_cancelled(path, token)?;
    let smart_rules=if rules.ocr_provider=="auto"{json!({"labels":rules.labels,"fields":rules.fields})}else{Value::Null};
    let extraction = json!({"engine":"rust-pdfium-8193-v2","profile":rules.profile,"scope":rules.scan_scope,"pages":rules.max_pages,"lang":rules.ocr_language,"dpi":rules.ocr_dpi,"ratio":rules.ocr_top_ratio,"options":rules.ocr_tesseract_config,"provider":rules.ocr_provider,"model":if rules.ocr_provider=="local"{""}else{cloud.model()},"cloudPages":if rules.ocr_provider=="local"{0}else{rules.gemini_max_pages},"smartRules":smart_rules,"prompt":if rules.ocr_provider=="local"{String::new()}else{cloud.prompt_fingerprint()}});
    let text_cache = cache_dir().join(format!("{}.json", digest(&format!("{key}|{extraction}"))));
    if rules.ocr_cache_enabled {
        if let Ok(bytes) = fs::read(&text_cache) {
            if let Ok(mut result) = serde_json::from_slice::<Extraction>(&bytes) {
                result.cached = true;
                return Ok(result);
            }
        }
    }
    let special = rules.profile != "standard";
    let pages = native_pdf::text_pages_cancelled(
        &local,
        if special {
            Some(1)
        } else if rules.scan_scope == "all" {
            None
        } else {
            Some(rules.max_pages)
        },
        token,
    )?;
    let has_text = pages.iter().any(|text| !text.is_empty());
    let native_fields = rename_rules::extract_fields(&pages.join("\n"), rules)?;
    let incomplete = !missing_required(&native_fields, rules).is_empty();
    let mut used_ocr = false;
    let mut used_gemini = false;
    let mut cacheable = true;
    let mut models = Vec::new();
    let mut fallback_reasons = Vec::new();
    let mut uncertain = false;
    let mut texts = Vec::new();
    for (index, text) in pages.into_iter().enumerate() {
        token.check()?;
        let local_needed = special || text.trim().chars().count() < 30;
        let cloud_needed = rules.ocr_provider == "gemini" || (rules.ocr_provider == "auto" && (local_needed || incomplete));
        if local_needed || cloud_needed {
            let rendered = native_pdf::render_page_cancelled(
                &local,
                index,
                rules.ocr_dpi as f64 / 72.0,
                0.0,
                rules.ocr_top_ratio,
                token,
            )?;
            if cloud_needed && index < rules.gemini_max_pages {
                match cloud.recognize(&rendered.png, token) {
                    Ok(result) => {
                        token.check()?;
                        texts.push(result.text);
                        used_gemini = true;
                        uncertain |= result.uncertain;
                        if !models.contains(&result.model) { models.push(result.model); }
                        continue;
                    },
                    Err(error) => {
                        token.check()?;
                        if error.code == "cancelled" { return Err(crate::scan_task::CANCELLED.into()); }
                        cacheable = false;
                        if !fallback_reasons.contains(&error.message) { fallback_reasons.push(error.message.clone()); }
                        app_log::event("WARN", "gemini_ocr_fallback", json!({"diagnosticId":diagnostic_id,"page":index+1,"code":error.code,"status":error.status,"reason":error.message}));
                    }
                }
            } else if cloud_needed {
                let reason = format!("Đã đạt giới hạn {} trang Gemini/PDF; các trang còn lại đọc trên máy.", rules.gemini_max_pages);
                if !fallback_reasons.contains(&reason) { fallback_reasons.push(reason); }
            }
            if !local_needed { texts.push(text); continue; }
            texts.push(native_pdf::ocr_cancelled(
                &rendered.png,
                &rules.ocr_language,
                &rules.ocr_tesseract_config,
                rules.ocr_dpi,
                token,
            )?);
            used_ocr = true;
        } else {
            texts.push(text);
        }
    }
    let combined_initial = texts.join("\n");
    let initial_fields = rename_rules::extract_fields(&combined_initial, rules)?;
    let initial_missing = missing_required(&initial_fields, rules).len();
    if rules.ocr_top_ratio < 0.98 && initial_missing > 0 && (used_ocr || used_gemini) {
        token.check()?;
        let full_rendered = native_pdf::render_page_cancelled(
            &local,
            0,
            rules.ocr_dpi as f64 / 72.0,
            0.0,
            1.0,
            token,
        )?;
        let mut rescue_chunk = None;
        let can_cloud =
            (rules.ocr_provider == "gemini" || rules.ocr_provider == "auto") && rules.gemini_max_pages > 0;
        if can_cloud {
            if let Ok(res) = cloud.recognize(&full_rendered.png, token) {
                used_gemini = true;
                uncertain |= res.uncertain;
                if !models.contains(&res.model) {
                    models.push(res.model);
                }
                rescue_chunk = Some(res.text);
            }
        }
        if rescue_chunk.is_none() {
            if let Ok(ocr_full) = native_pdf::ocr_cancelled(
                &full_rendered.png,
                &rules.ocr_language,
                &rules.ocr_tesseract_config,
                rules.ocr_dpi,
                token,
            ) {
                used_ocr = true;
                rescue_chunk = Some(ocr_full);
            }
        }
        if let Some(full_txt) = rescue_chunk {
            let rescued_text = format!("{full_txt}\n{combined_initial}");
            let rescued_fields = rename_rules::extract_fields(&rescued_text, rules)?;
            let rescued_missing = missing_required(&rescued_fields, rules).len();
            if rescued_missing < initial_missing {
                texts = vec![rescued_text];
                app_log::event(
                    "INFO",
                    "pdf_ocr_fullpage_rescue",
                    json!({
                        "diagnosticId": diagnostic_id,
                        "beforeMissing": initial_missing,
                        "afterMissing": rescued_missing
                    }),
                );
            }
        }
    }
    let source = if used_gemini {
        if used_ocr { "gemini+ocr" } else if has_text { "text+gemini" } else { "gemini" }
    } else if used_ocr {
        if has_text {
            "text+ocr"
        } else {
            "ocr"
        }
    } else {
        "text"
    }
    .to_string();
    let result = Extraction { text: texts.join("\n"), source, models, fallback_reasons, uncertain, cached: false };
    token.check()?;
    // Transient fallback results must never hide a recovered Gemini service.
    if rules.ocr_cache_enabled && cacheable { let _ = write_json(&text_cache, &json!(result)); }
    Ok(result)
}
#[cfg(test)]
fn process_pdf(path: &Path, rules: &Rules) -> Result<Value, String> {
    process_pdf_cancelled(path, rules, &Cancellation::default())
}
#[cfg(test)]
fn process_pdf_cancelled(
    path: &Path,
    rules: &Rules,
    token: &Cancellation,
) -> Result<Value, String> {
    process_pdf_using(path, rules, token, &GeminiOcr::configured(rules.gemini_timeout_secs))
}
fn process_pdf_using(path: &Path, rules: &Rules, token: &Cancellation, cloud: &dyn VisionOcr) -> Result<Value, String> {
    let started = std::time::Instant::now();
    let diagnostic_id = uuid::Uuid::new_v4().to_string();
    let result = (|| {
    let extracted = extract_text(path, rules, token, cloud, &diagnostic_id)?;
    token.check()?;
    let fields = rename_rules::extract_fields(&extracted.text, rules)?;
    let get = |key: &str| fields.get(key).map_or("", String::as_str);
    let name = rename_rules::build_name(path, &fields, rules)?;
    let (name, mut status) = rename_rules::unique_target(path, &name)?;
    let missing = missing_required(&fields, rules);
    let mut note = if !missing.is_empty() {
        status = "check".into();
        format!("Cần kiểm tra: thiếu {}.", missing.join(", "))
    } else if status == "conflict" {
        status = "check".into();
        "Tên đích đã tồn tại.".into()
    } else if status == "unchanged" {
        "Không thay đổi".into()
    } else {
        "Sẵn sàng".into()
    };
    if extracted.uncertain {
        status = "check".into();
        note = "Gemini đánh dấu có chi tiết chưa rõ; đối chiếu PDF và áp dụng sửa trước khi đổi tên.".into();
    }
    if !extracted.fallback_reasons.is_empty() {
        note.push_str(" · Dự phòng OCR máy: ");
        note.push_str(&extracted.fallback_reasons.join(" "));
    }
    app_log::event("INFO", "pdf_read_complete", json!({"diagnosticId":diagnostic_id,"source":extracted.source,"models":extracted.models,"cacheHit":extracted.cached,"fallbackCount":extracted.fallback_reasons.len(),"uncertain":extracted.uncertain,"elapsedMs":started.elapsed().as_millis()}));
    Ok(
        json!({"path":path.to_string_lossy(),"oldName":path.file_name().unwrap_or_default().to_string_lossy(),"newName":name,"documentNo":get("document_no"),"companyFull":get("company"),"companyShort":rename_rules::shorten_company(get("company"),rules),"vehicleNo":get("vehicle_no"),"customerSampleCode":get("customer_sample_code"),"date":get("date"),"taxCode":get("tax_code"),"textSource":extracted.source,"status":status,"note":note,"diagnosticId":diagnostic_id,"ocrInfo":{"models":extracted.models,"fallbackReasons":extracted.fallback_reasons,"uncertain":extracted.uncertain,"cacheHit":extracted.cached}}),
    )
    })();
    if let Err(error) = &result {
        if !token.is_cancelled() { app_log::event("ERROR", "pdf_read_failed", json!({"diagnosticId":diagnostic_id,"error":error,"elapsedMs":started.elapsed().as_millis()})); }
    }
    result.map_err(|error: String| format!("{error} (Log: {diagnostic_id})"))
}
#[cfg(test)]
mod tests {
    use super::*;
    struct FakeVision { calls: AtomicUsize, failed: std::sync::atomic::AtomicBool, uncertain: bool, id: String }
    impl FakeVision {
        fn new(failed: bool, uncertain: bool) -> Self { Self { calls: AtomicUsize::new(0), failed: std::sync::atomic::AtomicBool::new(failed), uncertain, id:format!("mock-{}",uuid::Uuid::new_v4()) } }
    }
    impl VisionOcr for FakeVision {
        fn model(&self) -> &str { &self.id }
        fn recognize(&self, png: &[u8], token: &Cancellation) -> Result<crate::ocr_provider::Recognition, crate::ocr_provider::Failure> {
            if token.is_cancelled() { return Err(crate::ocr_provider::Failure::cancelled()); }
            assert!(png.starts_with(&[137,80,78,71]));
            self.calls.fetch_add(1,Ordering::AcqRel);
            if self.failed.load(Ordering::Acquire) { return Err(crate::ocr_provider::Failure {code:"http_error",message:"Gemini hết quota (HTTP 429)".into(),status:Some(429)}); }
            Ok(crate::ocr_provider::Recognition {text:"Báo cáo số /Report No.: 26-123456\nTên khách hàng/Client's name: CÔNG TY TNHH HÀNG NGUYÊN\nĐịa chỉ/Address: ABC\nSố xe/Truck plate number: 51C-123.45\nMã mẫu: TFR26-D0165\nNgày: 05/12/2026\nMST: 0312345678".into(),uncertain:self.uncertain,model:self.id.clone()})
        }
    }
    #[test]
    fn gemini_feeds_v13_rules_falls_back_without_poisoning_cache_and_marks_uncertainty() {
        let fake=FakeVision::new(true,false);
        let rules=Rules::default().effective(&json!({"ocr_provider":"auto","ocr_cache_enabled":true})).unwrap();
        let token=Cancellation::default();
        let electronic=process_pdf_using(&fixture("embedded.pdf"),&rules,&token,&fake).unwrap();
        assert_eq!(electronic["textSource"],"text");assert_eq!(fake.calls.load(Ordering::Acquire),0);
        let fallback=process_pdf_using(&fixture("scanned.pdf"),&rules,&token,&fake).unwrap();
        assert_eq!(fallback["newName"],"AR_123456-01_HANG NGUYEN_FINAL.pdf");
        assert_eq!(fallback["textSource"],"ocr");assert!(fallback["note"].as_str().unwrap().contains("429"));
        fake.failed.store(false,Ordering::Release);
        let recovered=process_pdf_using(&fixture("scanned.pdf"),&rules,&token,&fake).unwrap();
        assert_eq!(recovered["textSource"],"gemini");assert_eq!(recovered["newName"],"AR_26-123456_HANG NGUYEN_FINAL.pdf");
        assert_eq!(recovered["ocrInfo"]["cacheHit"],false);
        let count=fake.calls.load(Ordering::Acquire);
        let cached=process_pdf_using(&fixture("scanned.pdf"),&rules,&token,&fake).unwrap();
        assert_eq!(cached["ocrInfo"]["cacheHit"],true);assert_eq!(fake.calls.load(Ordering::Acquire),count);
        let uncertain=FakeVision::new(false,true);
        let item=process_pdf_using(&fixture("scanned.pdf"),&rules,&token,&uncertain).unwrap();
        assert_eq!(item["status"],"check");assert_eq!(item["ocrInfo"]["uncertain"],true);
        let cancelled=Cancellation::default();cancelled.cancel();
        assert!(process_pdf_using(&fixture("scanned.pdf"),&rules,&cancelled,&fake).is_err());
        assert_eq!(fake.calls.load(Ordering::Acquire),count);
    }
    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }
    #[test]
    fn cancelling_pdf_job_releases_workers_and_new_generation_completes() {
        let directory = cache_dir().join(format!("cancel-pdf-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        for index in 0..40 {
            fs::copy(
                fixture("scanned.pdf"),
                directory.join(format!("{index}.pdf")),
            )
            .unwrap();
        }
        let client = uuid::Uuid::new_v4().to_string();
        let first = start_scan(
            json!({"clientId":client,"generation":1,"folder":directory,"scan_workers":1}),
        );
        let job = scan_jobs().get(first["jobId"].as_str().unwrap()).unwrap();
        let deadline = std::time::Instant::now();
        loop {
            let value = job.snapshot(Some(0));
            if !value["events"].as_array().unwrap().is_empty() {
                break;
            }
            assert!(deadline.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        cancel_scan(&json!({"clientId":client,"generation":1}));
        assert!(job.token.is_cancelled());
        let next =
            start_scan(json!({"clientId":client,"generation":2,"files":[fixture("embedded.pdf")]}));
        let next_id = next["jobId"].as_str().unwrap();
        let deadline = std::time::Instant::now();
        loop {
            let value = scan_status(next_id);
            if value["done"] == true {
                assert_eq!(value["result"]["ok"], true);
                assert_eq!(value["result"]["total"], 1);
                break;
            }
            assert!(deadline.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let deadline = std::time::Instant::now();
        while !job.worker_finished() {
            assert!(
                deadline.elapsed().as_secs() < 3,
                "cancelled workers must release their I/O/OCR"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        for index in 0..40 {
            fs::remove_file(directory.join(format!("{index}.pdf"))).unwrap();
        }
        fs::remove_dir(directory).unwrap();
    }
    #[test]
    fn native_pdf_ocr_profiles_preview_and_cache() {
        let embedded = fixture("embedded.pdf");
        let scanned = fixture("scanned.pdf");
        let pages = native_pdf::text_pages(&embedded, None).unwrap();
        assert_eq!(pages.len(), 2);
        assert!(pages[1].contains("123456-02"));
        let rules = Rules::from_value(&json!({})).unwrap();
        let item = process_pdf(&embedded, &rules).unwrap();
        assert_eq!(item["newName"], "AR_123456-01, 02_HANG NGUYEN_FINAL.pdf");
        assert_eq!(item["textSource"], "text");
        assert_eq!(item["status"], "ready");
        let first = rules
            .effective(&json!({"scan_scope":"first","max_pages":1}))
            .unwrap();
        assert_eq!(
            process_pdf(&embedded, &first).unwrap()["documentNo"],
            "123456-01"
        );
        let item = process_pdf(&scanned, &rules).unwrap();
        assert_eq!(item["textSource"], "ocr");
        assert_eq!(item["documentNo"], "123456-01");
        assert_eq!(item["companyShort"], "HANG NGUYEN");
        let mut cached = process_pdf(&scanned, &rules).unwrap();
        assert_eq!(cached["ocrInfo"]["cacheHit"], true);
        assert!(!cached["diagnosticId"].as_str().unwrap().is_empty());
        let mut original = item.clone();
        for value in [&mut cached, &mut original] { value.as_object_mut().unwrap().remove("diagnosticId");value.as_object_mut().unwrap().remove("ocrInfo"); }
        assert_eq!(cached, original);
        for profile in ["vehicle_report", "customer_sample"] {
            let special = rules.effective(&json!({"profile":profile})).unwrap();
            let item = process_pdf(&embedded, &special).unwrap();
            assert_eq!(item["documentNo"], "123456-01");
            assert_eq!(item["textSource"], "text+ocr");
            if profile == "vehicle_report" {
                assert_eq!(item["vehicleNo"], "51C12345");
                assert_eq!(
                    item["newName"],
                    "AR_123456-01_HANG NGUYEN_51C12345_FINAL.pdf"
                );
            } else {
                assert_eq!(item["customerSampleCode"], "TFR26-D0165");
                assert_eq!(
                    item["newName"],
                    "AR_123456-01_HANG NGUYEN_TFR26-D0165_FINAL.pdf"
                );
            }
        }
        let rendered = native_pdf::render_page(&embedded, 99, 1.25, 0.0, 1.0).unwrap();
        assert_eq!(rendered.page, 1);
        assert_eq!(rendered.count, 2);
        let image = image::load_from_memory(&rendered.png).unwrap();
        assert_eq!(image.width(), 744);
        assert_eq!(image.height(), 1053);
        let preview = request(&json!({"action":"preview","path":embedded,"page":0,"fitWidth":400}));
        assert_eq!(preview["ok"], true);
        assert!(preview["image"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(
            !native_pdf::split_options("--psm 6 -c 'tessedit_char_whitelist=ABC 123'")
                .unwrap()
                .is_empty()
        );
        assert!(native_pdf::split_options("--psm 99").is_err());
    }
    #[test]
    fn scan_jobs_duplicates_unicode_paths_and_rebuild() {
        let directory = cache_dir().join(format!("test-kiểm-thử-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let a = directory.join("a.pdf");
        let b = directory.join("b.PDF");
        fs::copy(fixture("embedded.pdf"), &a).unwrap();
        fs::copy(&a, &b).unwrap();
        let corrupt = directory.join("corrupt.pdf");
        fs::write(&corrupt, b"broken PDF").unwrap();
        let job = start_scan(json!({"folder":directory,"recursive":true}));
        assert_eq!(job["ok"], true);
        let id = job["jobId"].as_str().unwrap();
        let started = std::time::Instant::now();
        let response = loop {
            let value = scan_status(id);
            if value["done"] == true {
                break value["result"].clone();
            }
            assert!(started.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(response["total"], 3);
        assert_eq!(response["check"], 3);
        assert!(response["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["note"].as_str().unwrap().contains("Trùng tên")));
        let rebuilt = request(
            &json!({"action":"rebuild","item":{"path":a,"documentNo":"26-123456","companyFull":"CONG TY TNHH HANG NGUYEN"}}),
        );
        assert_eq!(rebuilt["newName"], "AR_26-123456_HANG NGUYEN_FINAL.pdf");
        let manual = request(
            &json!({"action":"rebuild","rebuildName":false,"item":{"path":a,"newName":"../bad.pdf"}}),
        );
        assert_eq!(manual["ok"], false);
        let original_key = local_pdf(&a).unwrap().1;
        fs::copy(fixture("scanned.pdf"), &a).unwrap();
        assert_ne!(local_pdf(&a).unwrap().1, original_key);
        for path in [a, b, corrupt] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(directory).unwrap();
        assert_eq!(request(&json!({"files":["missing.pdf"]}))["ok"], false);
    }
}
