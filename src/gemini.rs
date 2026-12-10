use crate::{config, document_input, file_cache, win_fs};
use base64::Engine;
use parking_lot::Mutex;
use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const STRONG_VERIFY_MODEL: &str = "gemini-3.8-flash";
pub const PRO_VERIFY_MODEL: &str = "gemini-3.1-pro";
pub const FALLBACK_MODELS: &[&str] = &[
    "gemini-3.8-flash",
    "gemini-3.6-flash",
    "gemini-3.5-flash",
    "gemini-3.5-flash-lite",
    "gemini-3.1-flash-lite",
    "gemini-2.5-flash",
    "gemini-2.5-flash-lite",
    "gemini-3.1-pro",
    "gemini-2.5-pro",
];

struct ModelCache {
    cached_at: Option<Instant>,
    models: Vec<Value>,
    recommended: String,
    unavailable: HashSet<String>,
    cooldowns: HashMap<String, Instant>,
}

static MODEL_CACHE: OnceLock<Mutex<ModelCache>> = OnceLock::new();
#[cfg(test)]
thread_local! { static DENY_NETWORK:std::cell::Cell<bool>=const{std::cell::Cell::new(false)}; }

fn mcache() -> &'static Mutex<ModelCache> {
    MODEL_CACHE.get_or_init(|| {
        Mutex::new(ModelCache {
            cached_at: None,
            models: Vec::new(),
            recommended: String::new(),
            unavailable: HashSet::new(),
            cooldowns: HashMap::new(),
        })
    })
}

pub fn clear_model_cache() {
    let mut c = mcache().lock();
    c.cached_at = None;
    c.models.clear();
    c.recommended.clear();
    c.unavailable.clear();
    c.cooldowns.clear();
}

pub fn mark_model_cooldown(model: &str, secs: u64) {
    if model.trim().is_empty() {
        return;
    }
    let mut c = mcache().lock();
    let now = Instant::now();
    c.cooldowns.retain(|_, until| *until > now);
    c.cooldowns
        .insert(model.trim().to_string(), now + Duration::from_secs(secs));
}

pub fn mark_model_unavailable(model: &str) {
    if model.trim().is_empty() {
        return;
    }
    let mut c = mcache().lock();
    c.unavailable.insert(model.trim().to_string());
    c.cached_at = None;
}

pub fn is_model_unavailable(model: &str) -> bool {
    mcache().lock().unavailable.contains(model.trim())
}

pub fn is_model_cooling_down(model: &str) -> bool {
    let mut c = mcache().lock();
    let now = Instant::now();
    c.cooldowns.retain(|_, until| *until > now);
    c.cooldowns
        .get(model.trim())
        .is_some_and(|until| *until > now)
}

pub fn ocr_cache_dir() -> PathBuf {
    let dir = config::base_dir().join("gemini_cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn ocr_cache_stats() -> (usize, f64) {
    let dir = ocr_cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return (0, 0.0);
    };
    let mut count = 0usize;
    let mut total = 0u64;
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("txt") {
            if let Ok(m) = e.metadata() {
                count += 1;
                total += m.len();
            }
        }
    }
    (count, (total as f64 / 1024.0 * 10.0).round() / 10.0)
}

pub fn clear_all_ocr_cache() {
    let dir = ocr_cache_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub fn get_ocr_cache_path(actual_path: &Path) -> Option<PathBuf> {
    let meta = fs::metadata(actual_path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let sig = format!(
        "ocr-v4-local-lines|{}|{}|{}",
        actual_path.to_string_lossy().to_lowercase(),
        meta.len(),
        mtime
    );
    let hash = Sha256::digest(sig.as_bytes());
    let mut hex = String::with_capacity(16);
    for b in &hash[..8] {
        hex.push_str(&format!("{:02x}", b));
    }
    Some(ocr_cache_dir().join(format!("{}.txt", hex)))
}

fn is_inline_binary_ext(ext: &str) -> bool {
    document_input::is_binary(ext)
}

fn source_key(path: &str) -> String {
    format!("{:x}", Sha256::digest(path.trim().replace('/', "\\").to_lowercase().as_bytes()))
}

fn read_cached_text(path: &Path) -> Option<String> {
    let size = fs::metadata(path).ok()?.len();
    if size == 0 || size > 2 * 1024 * 1024 { return None; }
    document_input::nonempty_text(&fs::read_to_string(path).ok()?).ok()
}
pub fn has_text_cache(path:&Path)->bool { read_cached_text(path).is_some() }
pub fn forget_snapshot(requested:&str) {
    let actual=win_fs::resolve_actual_path(requested);
    for alias in [requested.to_string(),actual.to_string_lossy().into_owned()] {
        let _=fs::remove_file(ocr_cache_dir().join(format!("source-{}.json",source_key(&alias))));
    }
}

// This receipt links a path to the exact last verified text snapshot. It permits
// an offline cache without guessing which document a random .txt cache belongs to.
fn remember_snapshot(requested: &str, actual: &Path, cache: &Path) {
    let Some(text) = read_cached_text(cache) else { return; };
    let receipt = json!({"version":1,"cacheFile":cache.file_name().unwrap_or_default().to_string_lossy(),
        "textHash":format!("{:x}",Sha256::digest(text.as_bytes())),
        "name":actual.file_name().unwrap_or_default().to_string_lossy(),
        "savedAt":chrono::Utc::now().to_rfc3339()});
    let Ok(bytes) = serde_json::to_vec(&receipt) else { return; };
    for alias in [requested.to_string(), actual.to_string_lossy().into_owned()] {
        let path=ocr_cache_dir().join(format!("source-{}.json",source_key(&alias)));
        let _=crate::storage::atomic_write(&path,&bytes);
    }
}

fn offline_snapshot(requested: &str) -> Option<(String,String,String)> {
    let path=ocr_cache_dir().join(format!("source-{}.json",source_key(requested)));
    if fs::metadata(&path).ok()?.len()>4096 { return None; }
    let receipt:Value=serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if receipt["version"]!=1 { return None; }
    let name=receipt["cacheFile"].as_str()?;
    if !Regex::new(r"^[a-f0-9]{16}\.txt$").unwrap().is_match(name) { return None; }
    let text=read_cached_text(&ocr_cache_dir().join(name))?;
    if format!("{:x}",Sha256::digest(text.as_bytes()))!=receipt["textHash"].as_str()? { return None; }
    Some((text,receipt["name"].as_str()?.to_string(),receipt["savedAt"].as_str()?.to_string()))
}

fn cache_text(requested: &str, actual: &Path, text: &str) {
    if crate::gemini_jobs::current_token().is_cancelled(){return;}
    if crate::document_ocr::has_unresolved(text) { return; }
    if let Some(path)=get_ocr_cache_path(actual) {
        if crate::storage::atomic_write(&path,text.as_bytes()).is_ok() { remember_snapshot(requested,actual,&path); }
    }
}

pub fn input_status(body: &Value) -> Value {
    let requested=body["filePath"].as_str().unwrap_or("").trim();
    let preview=body["extractedText"].as_str().unwrap_or("");
    let force=body["forceRescan"].as_bool().unwrap_or(false);
    let use_cache=body["useCache"].as_bool().unwrap_or(true) && !force;
    let result:Result<Value,String>=(|| {
        if requested.is_empty() {
            if body["fileName"].as_str().unwrap_or("").trim().is_empty() { return Err("Chưa chọn file và không có cache tài liệu để phân tích.".into()); }
            document_input::nonempty_text(preview)?;
            return Ok(json!({"source":"preview-text","cached":false,"resolvedName":body["fileName"]}));
        }
        let actual=win_fs::resolve_actual_path(requested);
        if !actual.is_file() || document_input::extension(&actual)=="lnk" {
            if use_cache {
                if let Some((_,name,saved))=offline_snapshot(requested) { return Ok(json!({"source":"offline-cache","cached":true,"resolvedName":name,"savedAt":saved})); }
            }
            return Err("Không đọc được file gốc và không có cache hợp lệ của file này. Kiểm tra đường dẫn, quyền đọc hoặc ổ mạng; chưa gọi Gemini.".into());
        }
        let name=actual.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if use_cache {
            if let Some(path)=get_ocr_cache_path(&actual) {
                if let Some(text)=read_cached_text(&path) {
                    remember_snapshot(requested,&actual,&path);
                    return Ok(json!({"source":"cache","cached":true,"resolvedName":name,"chars":text.chars().count(),"ocr":crate::document_ocr::metadata(&path)}));
                }
            }
        }
        let bytes=document_input::read_bytes(&actual)?;
        let ext=document_input::extension(&actual);
        if is_inline_binary_ext(&ext) {document_input::validate_binary(&ext,&bytes)?;}else{document_input::read_text(&actual,&bytes)?;}
        let ocr=get_ocr_cache_path(&actual).and_then(|p|crate::document_ocr::metadata(&p));
        Ok(json!({"source":"file","cached":false,"resolvedName":name,"bytes":bytes.len(),"ocr":ocr,"kind":if document_input::is_office(&ext){"office"}else if is_inline_binary_ext(&ext){"document"}else{"text"}}))
    })();
    match result {
        Ok(mut value)=>{value["ok"]=json!(true);value["usable"]=json!(true);value}
        Err(error)=>json!({"ok":false,"usable":false,"inputUnavailable":true,"error":error})
    }
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "txt" | "log" | "csv" | "ini" | "md" => "text/plain; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

fn http_json(method: &str, url: &str, body: Option<&Value>, timeout_secs: u64) -> Result<Value, String> {
    #[cfg(test)]
    DENY_NETWORK.with(|deny|assert!(!deny.get(),"A document validation test tried to call Gemini"));
    let token=crate::gemini_jobs::current_token();
    let (method,url,body)=(method.to_owned(),url.to_owned(),body.cloned());
    crate::cancellable_http::run(&token,move|token|http_json_blocking(&method,&url,body.as_ref(),timeout_secs,&token))?
}
fn http_json_blocking(method:&str,url:&str,body:Option<&Value>,timeout_secs:u64,token:&crate::scan_task::Cancellation)->Result<Value,String> {
    token.check()?;
    let agent=crate::cancellable_http::agent(token);
    let req = if method == "POST" {
        agent.post(url)
    } else {
        agent.get(url)
    }
    .set("Accept", "application/json")
    .set("User-Agent", &format!("VietNQFileBridge/{}", config::APP_VERSION))
    .timeout(Duration::from_secs(timeout_secs));

    let resp = match body {
        Some(b) => req.send_json(b.clone()),
        None => req.call(),
    };

    match resp {
        Ok(r) => r.into_json::<Value>().map_err(|e| format!("Lỗi JSON Gemini: {}", e)),
        Err(ureq::Error::Status(code, r)) => {
            let txt = r.into_string().unwrap_or_default();
            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                if let Some(msg) = v["error"]["message"].as_str() {
                    return Err(format!("Gemini API ({}): {}", code, msg));
                }
            }
            Err(format!("HTTP {}: {}", code, txt))
        }
        Err(e) => Err(format!("Lỗi kết nối Gemini API: {}", e)),
    }
}

fn score_model(lower_id: &str) -> (f64, f64) {
    let re_ver = Regex::new(r"gemini-(\d+)(?:\.(\d+))?").unwrap();
    let (mut major, mut minor) = (0.0, 0.0);
    if let Some(cap) = re_ver.captures(lower_id) {
        major = cap.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0.0);
        minor = cap.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0.0);
    }
    let is_lite = lower_id.contains("lite");
    let is_standard_tier = lower_id.contains("flash") || lower_id.contains("pro");
    // Unknown codenames (e.g. gemini-4-neon/argon/carbon/hydrogen) must never outrank stable Flash/Pro models.
    let version_score = if is_standard_tier {
        major * 10000.0 + minor * 100.0
    } else {
        0.0
    };
    let mut score = if is_standard_tier {
        version_score
    } else {
        major * 100.0 + minor * 10.0 - 25000.0
    };

    if lower_id.contains("flash") && !is_lite {
        score += 28.0;
    } else if lower_id.contains("pro") {
        score += 20.0;
    } else if is_lite {
        score += 10.0;
    } else {
        score += 5.0;
    }

    let is_exp = lower_id.contains("-exp") || lower_id.contains("experimental");
    let is_preview = lower_id.contains("preview");
    let is_latest = lower_id.ends_with("-latest");
    let re_date = Regex::new(r"-\d{2}-\d{2}$|-\d{3}$|-\d{4}$").unwrap();
    let has_date = re_date.is_match(lower_id);

    if !is_exp && !is_preview && !has_date {
        score += 45.0;
    } else if is_latest {
        score += 40.0;
    } else if is_preview && !has_date {
        score += 25.0;
    } else if is_preview {
        score += 18.0;
    } else if is_exp {
        score += 8.0;
    }

    if has_date {
        score -= 6.0;
    }
    if lower_id.contains("thinking") {
        score -= 3.0;
    }
    if lower_id.contains("vision") {
        score -= 20.0;
    }
    (score, version_score)
}

pub fn fetch_models(api_key: &str, force_refresh: bool) -> Result<(Vec<Value>, String), String> {
    {
        let c = mcache().lock();
        if !force_refresh
            && !c.models.is_empty()
            && c.cached_at.map(|t| t.elapsed() < Duration::from_secs(600)).unwrap_or(false)
        {
            return Ok((c.models.clone(), c.recommended.clone()));
        }
    }

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100&key={}",
        urlencoding::encode(api_key)
    );
    let data = http_json("GET", &url, None, 20)?;
    let raw = data["models"].as_array().cloned().unwrap_or_default();

    let unavailable_snap: HashSet<String> = mcache().lock().unavailable.clone();
    let mut scored: Vec<(f64, f64, Value)> = Vec::new();

    for m in raw {
        let full = m["name"].as_str().unwrap_or("");
        if !full.to_ascii_lowercase().starts_with("models/gemini-") {
            continue;
        }
        let id = &full["models/".len()..];
        let lower = id.to_ascii_lowercase();

        let supports_gen = m["supportedGenerationMethods"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case("generateContent")).unwrap_or(false))
            })
            .unwrap_or(false);
        if !supports_gen {
            continue;
        }

        if ["embedding", "aqa", "tts", "imagen", "veo", "robotics", "computer-use", "image-generation", "-image", "live-", "native-audio", "legacy"]
            .iter()
            .any(|bad| lower.contains(bad))
        {
            continue;
        }

        let desc = m["description"].as_str().unwrap_or("");
        let dl = desc.to_ascii_lowercase();
        if dl.contains("deprecated") || dl.contains("discontinued") || dl.contains("no longer available") {
            continue;
        }
        if unavailable_snap.contains(id) {
            continue;
        }

        let display = m["displayName"].as_str().unwrap_or(id);
        let (auto_score, ver_score) = score_model(&lower);
        let entry = json!({
            "id": id,
            "displayName": display,
            "description": desc,
            "inputTokenLimit": m["inputTokenLimit"],
            "outputTokenLimit": m["outputTokenLimit"]
        });
        scored.push((auto_score, ver_score, entry));
    }

    if scored.is_empty() {
        return Err("API Key không trả về model Gemini nào hỗ trợ generateContent.".to_string());
    }

    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal))
    });

    let best = scored
        .iter()
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap();
    let recommended = best.2["id"].as_str().unwrap_or("").to_string();
    let list: Vec<Value> = scored.into_iter().map(|x| x.2).collect();

    {
        let mut c = mcache().lock();
        c.models = list.clone();
        c.recommended = recommended.clone();
        c.cached_at = Some(Instant::now());
    }
    Ok((list, recommended))
}

fn extract_reply(resp: &Value) -> String {
    if let Some(cands) = resp["candidates"].as_array() {
        for c in cands {
            if let Some(parts) = c["content"]["parts"].as_array() {
                let mut out = String::new();
                for p in parts {
                    if let Some(t) = p["text"].as_str() {
                        out.push_str(t);
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
            if let Some(reason) = c["finishReason"].as_str() {
                return format!("(Gemini dừng trả lời với lý do: {})", reason);
            }
        }
    }
    "(Gemini không trả về nội dung văn bản.)".to_string()
}

pub fn classify_gemini_error(err: &str) -> (Option<u16>, bool, bool) {
    static RE_STATUS: OnceLock<Regex> = OnceLock::new();
    let status = RE_STATUS
        .get_or_init(|| Regex::new(r"(?:Gemini API \(|HTTP )(\d{3})(?:\)|:)").unwrap())
        .captures(err)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u16>().ok());

    if matches!(status, Some(400 | 401 | 403)) {
        return (status, false, false);
    }

    let low = err.to_ascii_lowercase();
    let unavailable = status == Some(404)
        || low.contains("no longer available")
        || low.contains("is not found")
        || low.contains("not supported for generatecontent");

    let transient = matches!(status, Some(429 | 500 | 502 | 503 | 504))
        || low.contains("resource_exhausted")
        || low.contains("quota")
        || low.contains("rate limit")
        || low.contains("overloaded")
        || low.contains("temporarily unavailable")
        || low.contains("timed out")
        || low.contains("timeout")
        || low.contains("lỗi kết nối");

    (status, unavailable, transient)
}

pub fn candidate_fallback_models(
    api_key: &str,
    primary: &str,
    tried: &HashSet<String>,
    suggested: Option<&str>,
    allow_fetch: bool,
) -> Vec<String> {
    if allow_fetch {
        let need_fetch = {
            let c = mcache().lock();
            c.models.is_empty()
        };
        if need_fetch && !api_key.trim().is_empty() {
            let _ = fetch_models(api_key, false);
        }
    }

    let now = Instant::now();
    let (rec, cached_ids, unavailable, cooldowns) = {
        let mut c = mcache().lock();
        c.cooldowns.retain(|_, until| *until > now);
        let ids: Vec<String> = c
            .models
            .iter()
            .filter_map(|m| m["id"].as_str().map(ToString::to_string))
            .collect();
        (
            c.recommended.clone(),
            ids,
            c.unavailable.clone(),
            c.cooldowns.clone(),
        )
    };

    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push_if_ok = |id: &str| {
        let t = id.trim();
        if t.is_empty()
            || t == primary
            || tried.contains(t)
            || unavailable.contains(t)
            || cooldowns.get(t).is_some_and(|u| *u > now)
            || !seen.insert(t.to_string())
        {
            return;
        }
        out.push(t.to_string());
    };

    if let Some(s) = suggested {
        push_if_ok(s);
    }
    if !rec.is_empty() {
        push_if_ok(&rec);
    }
    for id in &cached_ids {
        push_if_ok(id);
    }
    for &id in FALLBACK_MODELS {
        push_if_ok(id);
    }
    out
}

pub fn call_raw_with_fallback(
    api_key: &str,
    requested_model: &str,
    payload: &Value,
    timeout_secs: u64,
) -> Result<(Value, String, Option<String>), (String, Option<u16>)> {
    let req_trimmed = requested_model.trim();
    let is_auto = req_trimmed.is_empty() || req_trimmed.eq_ignore_ascii_case("auto");
    let mut resolved = if !is_auto {
        req_trimmed.to_string()
    } else {
        let saved = config::get_gemini_model();
        if !saved.is_empty() && !saved.eq_ignore_ascii_case("auto") && req_trimmed.is_empty() {
            saved
        } else {
            match fetch_models(api_key, false) {
                Ok((_, rec)) if !rec.is_empty() => rec,
                _ => FALLBACK_MODELS[0].to_string(),
            }
        }
    };

    let initial_model = resolved.clone();
    let mut tried: HashSet<String> = HashSet::new();
    if is_model_unavailable(&resolved) || is_model_cooling_down(&resolved) {
        let cands = candidate_fallback_models(api_key, &resolved, &tried, None, true);
        if let Some(alt) = cands.into_iter().next() {
            tried.insert(resolved.clone());
            resolved = alt;
        }
    }

    let re_sug = Regex::new(r"(?i)use\s+models/([a-zA-Z0-9._-]+)").unwrap();

    for attempt in 0..4 {
        tried.insert(resolved.clone());
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            urlencoding::encode(&resolved),
            urlencoding::encode(api_key)
        );
        match http_json("POST", &url, Some(payload), timeout_secs) {
            Ok(resp) => {
                let fallback_from = if resolved != initial_model {
                    Some(initial_model)
                } else {
                    None
                };
                return Ok((resp, resolved, fallback_from));
            }
            Err(err) => {
                let (status, unavailable, transient) = classify_gemini_error(&err);
                if (unavailable || transient) && attempt < 3 {
                    if unavailable {
                        mark_model_unavailable(&resolved);
                        let _ = fetch_models(api_key, true);
                    } else {
                        mark_model_cooldown(&resolved, if status == Some(429) { 60 } else { 30 });
                    }
                    let suggested = re_sug.captures(&err).map(|cap| cap[1].to_string());
                    let cands = candidate_fallback_models(
                        api_key,
                        &resolved,
                        &tried,
                        suggested.as_deref(),
                        true,
                    );
                    if let Some(next) = cands.into_iter().next() {
                        crate::app_log::event(
                            "WARN",
                            "gemini_model_fallback",
                            json!({
                                "from": resolved,
                                "to": next,
                                "status": status,
                                "unavailable": unavailable
                            }),
                        );
                        resolved = next;
                        continue;
                    }
                }
                return Err((err, status));
            }
        }
    }
    Err(("Không gọi được Gemini API sau 4 lần thử.".to_string(), None))
}

pub fn call_with_fallback(
    api_key: &str,
    requested_model: &str,
    payload: &Value,
) -> Result<(String, String), String> {
    call_raw_with_fallback(api_key, requested_model, payload, 240)
        .map(|(resp, used_model, _)| (extract_reply(&resp), used_model))
        .map_err(|(err, _)| err)
}

pub fn ensure_binary_cached(
    api_key: &str,
    requested_model: &str,
    actual_path: &Path,
    force_rescan: bool,
) -> Result<(String, bool, String), String> {
    let token=crate::gemini_jobs::current_token();token.check()?;
    let cache_path = get_ocr_cache_path(actual_path);
    if !force_rescan {
        if let Some(cp) = &cache_path {
            if let Some(text)=read_cached_text(cp) {return Ok((text,true,String::new()));}
        }
    }

    // Read from local SSD cache first (massive speedup on VPN mapped drives!)
    let (local_path, _) = file_cache::get_or_cache(actual_path);token.check()?;
    let meta = fs::metadata(&local_path).map_err(|e| format!("Không đọc được file: {}", e))?;
    if meta.len() > 18 * 1024 * 1024 {
        return Err(format!(
            "File quá lớn (> 18 MB) để gửi trực tiếp cho Gemini: {}",
            actual_path.file_name().unwrap_or_default().to_string_lossy()
        ));
    }

    let bytes = document_input::read_bytes(&local_path)?;
    let ext = actual_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    document_input::validate_binary(&ext,&bytes)?;

    // Hybrid Tier 1 (<50ms, 100% exact, 0 tokens): pure electronic PDF text extraction!
    // Scanned/handwritten PDFs automatically return None and go straight to Gemini Vision.
    if ext == "pdf" {
        if let Some(fast_text) = crate::ocr_opt::try_extract_electronic_pdf_text(&bytes) {
            token.check()?;
            if let Some(cp) = &cache_path {
                let _ = fs::write(cp, format!("\u{feff}{}", fast_text));
            }
            if let Some(cp)=&cache_path {
                let report=json!({"version":1,"engine":"pdf-text","report":{"pages":fast_text.matches("=== TRANG ").count(),"localLines":fast_text.lines().count(),"regions":0,"cloudCalls":0,"unresolved":0}});
                let _=crate::storage::atomic_write(&crate::document_ocr::metadata_path(cp),&serde_json::to_vec(&report).unwrap_or_default());
            }
            return Ok((fast_text, false, "rust-pdf-text (0ms)".to_string()));
        }
    }

    // Local OCR keeps printed text. Only uncertain/numerical handwritten regions
    // are sent to Gemini; the old full-document path remains a renderer fallback.
    let local_read=crate::document_ocr::read(&local_path,&bytes,api_key,requested_model,&ocr_cache_dir(),force_rescan,&token);
    if get_ocr_cache_path(actual_path)!=cache_path {return Err("File đã thay đổi khi đang OCR; đọc lại tài liệu hiện tại.".into());}
    token.check()?;
    if let Ok(mut output)=local_read {
        output.text=document_input::nonempty_text(&output.text)?;
        if let Some(cp)=&cache_path {
            crate::document_ocr::save_metadata(cp,&output);
            if output.report.unresolved == 0 {
                let _=crate::storage::atomic_write(cp,output.text.as_bytes());
            } else { let _=fs::remove_file(cp); }
        }
        let used=if output.report.models.is_empty() { "local-rapidocr".to_owned() } else {format!("local+{}",output.report.models.join(","))};
        return Ok((document_input::nonempty_text(&output.text)?,false,used));
    }

    // Hybrid Tier 2: optimize standalone scan/handwritten image (1600px + contrast boost)
    let (send_bytes, send_mime): (Vec<u8>, &str) = if matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
        if let Some((opt, omime)) = crate::ocr_opt::optimize_image_for_ocr(&bytes, 1600, true) {
            (opt, omime)
        } else {
            (bytes, mime_for_ext(&ext).split(';').next().unwrap_or("application/octet-stream"))
        }
    } else {
        (bytes, mime_for_ext(&ext).split(';').next().unwrap_or("application/octet-stream"))
    };

    let b64 = base64::engine::general_purpose::STANDARD.encode(&send_bytes);

    let ocr_payload = json!({
        "contents": [{
            "role": "user",
            "parts": [
                { "inlineData": { "mimeType": send_mime, "data": b64 } },
                { "text": "Hãy đọc và trích xuất ĐẦY ĐỦ toàn bộ nội dung tài liệu phòng thí nghiệm này theo ĐÚNG THỨ TỰ TỪNG TRANG PDF (từ Trang 1 đến trang cuối) để lưu làm bản text tra cứu lại cho nhiều mã mẫu khác nhau.\nYêu cầu BẮT BUỘC:\n- Mở đầu mỗi trang bằng dòng đúng định dạng: `=== TRANG 1 ===`, `=== TRANG 2 ===`, ... (đúng số thứ tự trang trong file PDF).\n- Ghi rõ tiêu đề biểu mẫu, chỉ tiêu, phương pháp (ISO/TCVN/NMKL/AOAC...), ngày kiểm.\n- Với MỌI mã mẫu (Sample Code) xuất hiện trên trang đó: ghi nguyên 1 dòng đầy đủ: `Mã mẫu | KL mẫu | SPW | các cột độ pha loãng/số đếm viết tay | Kết quả ghi trên sổ | Đơn vị | LOD/LOQ`.\n- Đọc thật cẩn thận chữ viết tay và số (không bỏ sót bất kỳ mã mẫu nào). Nếu chỗ nào mờ/gạch xóa, ghi chú rõ." }
            ]
        }]
    });

    let (extracted, used_model) = call_with_fallback(api_key, requested_model, &ocr_payload)?;
    if get_ocr_cache_path(actual_path)!=cache_path {return Err("File đã thay đổi khi đang OCR; đọc lại tài liệu hiện tại.".into());}
    if !extracted.trim().is_empty() {
        if let Some(cp) = &cache_path {
            let _ = fs::write(cp, format!("\u{feff}{}", extracted));
        }
    }
    let extracted=document_input::nonempty_text(&extracted)?;
    Ok((extracted, false, used_model))
}

pub fn get_document_text(
    api_key: &str,
    requested_model: &str,
    file_path: &str,
    extracted_text: &str,
    use_cache: bool,
    force_rescan: bool,
) -> Result<(Option<String>, String, bool), String> {
    let token=crate::gemini_jobs::current_token();token.check()?;
    if !file_path.trim().is_empty() {
        let actual = win_fs::resolve_actual_path(file_path);
        if !actual.is_file() || document_input::extension(&actual)=="lnk" {
            if use_cache && !force_rescan {
                if let Some((text,name,_))=offline_snapshot(file_path) { return Ok((Some(text),name,true)); }
            }
            return Err("Không đọc được file gốc và không có cache hợp lệ của file này; chưa gọi Gemini.".into());
        }
        if actual.is_file() {
            let fname = actual
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ext = actual
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if use_cache && !force_rescan {
                if let Some(cp)=get_ocr_cache_path(&actual) {
                    if let Some(text)=read_cached_text(&cp) {
                        remember_snapshot(file_path,&actual,&cp);
                        return Ok((Some(text),fname,true));
                    }
                }
            }
            if is_inline_binary_ext(&ext) {
                if use_cache {
                    let source_version=get_ocr_cache_path(&actual);
                    let (txt, from_cache, _) =
                        ensure_binary_cached(api_key, requested_model, &actual, force_rescan)?;
                    if get_ocr_cache_path(&actual)!=source_version {return Err("File đã thay đổi khi đang OCR; đọc lại tài liệu hiện tại.".into());}
                    let txt=document_input::nonempty_text(&txt)?;
                    cache_text(file_path,&actual,&txt);
                    return Ok((Some(txt), fname, from_cache));
                }
                return Ok((None, fname, false));
            }
            let (local_p, _) = file_cache::get_or_cache(&actual);token.check()?;
            let bytes=document_input::read_bytes(&local_p)?;
            let text=document_input::read_text(&actual,&bytes)?;
            token.check()?;
            if use_cache { cache_text(file_path,&actual,&text); }
            return Ok((Some(text),fname,false));
        }
    }
    if !extracted_text.trim().is_empty() {
        let clipped: String = extracted_text.chars().take(120_000).collect();
        return Ok((Some(clipped), String::new(), false));
    }
    Err("Chưa chọn file và không có cache tài liệu để phân tích.".into())
}

pub fn handle_ask(body: &Value) -> Value {
    let input=input_status(body);
    if input["ok"]!=true { return input; }
    let api_key = config::read_ini("GeminiApiKey");
    if api_key.trim().is_empty() {
        return json!({ "ok": false, "needKey": true, "error": "Chưa cấu hình Gemini API Key." });
    }
    let prompt = body["prompt"].as_str().unwrap_or("").trim();
    if prompt.is_empty() {
        return json!({ "ok": false, "error": "Nội dung câu hỏi đang trống." });
    }
    let requested_model = body["model"].as_str().unwrap_or("").trim();
    let file_path = body["filePath"].as_str().unwrap_or("").trim();
    let extracted_text = body["extractedText"].as_str().unwrap_or("");
    let file_name = body["fileName"].as_str().unwrap_or("").trim();
    let row_info_text = body["rowInfoText"].as_str().unwrap_or("").trim();
    let use_cache = body.get("useCache").and_then(|v| v.as_bool()).unwrap_or(true);
    let force_rescan = body.get("forceRescan").and_then(|v| v.as_bool()).unwrap_or(false);

    let mut user_parts: Vec<Value> = Vec::new();
    let mut resolved_name = file_name.to_string();
    let mut from_cache = false;

    if !file_path.is_empty() || !extracted_text.trim().is_empty() {
        match get_document_text(&api_key, requested_model, file_path, extracted_text, use_cache, force_rescan) {
            Ok((Some(doc_text), rname, fc)) => {
                if !rname.is_empty() {
                    resolved_name = rname;
                }
                from_cache = fc;
                if !doc_text.trim().is_empty() {
                    user_parts.push(json!({
                        "text": format!("[Nội dung tài liệu: {}]\n{}", if resolved_name.is_empty() { "File đang xem" } else { &resolved_name }, doc_text)
                    }));
                } else { return json!({"ok":false,"inputUnavailable":true,"error":"File hoặc cache không có nội dung; chưa gọi Gemini."}); }
            }
            Ok((None, rname, _)) => {
                if !rname.is_empty() {
                    resolved_name = rname;
                }
                let actual = win_fs::resolve_actual_path(file_path);
                let (local_p, _) = file_cache::get_or_cache(&actual);
                match document_input::read_bytes(&local_p) {
                    Ok(bytes) => {
                        let ext = actual.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        let mime = mime_for_ext(&ext).split(';').next().unwrap_or("application/octet-stream");
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        user_parts.push(json!({ "inlineData": { "mimeType": mime, "data": b64 } }));
                    }
                    _ => return json!({ "ok": false, "error": "File quá lớn (> 18 MB) hoặc không đọc được." }),
                }
            }
            Err(e) => return json!({ "ok": false, "error": e }),
        }
    }

    if !row_info_text.is_empty() {
        user_parts.push(json!({ "text": format!("[Dữ liệu dòng hiện tại trên lưới Arito ERP]\n{}", row_info_text) }));
    }
    user_parts.push(json!({ "text": prompt }));

    let mut contents: Vec<Value> = Vec::new();
    if let Some(hist) = body["history"].as_array() {
        let start = hist.len().saturating_sub(10);
        for h in &hist[start..] {
            let role = if h["role"].as_str() == Some("model") { "model" } else { "user" };
            let t = h["text"].as_str().unwrap_or("");
            if !t.trim().is_empty() {
                contents.push(json!({ "role": role, "parts": [{ "text": t }] }));
            }
        }
    }
    contents.push(json!({ "role": "user", "parts": user_parts }));

    let payload = json!({
        "systemInstruction": {
            "parts": [{
                "text": "Bạn là trợ lý AI chuyên về phòng thí nghiệm kiểm nghiệm và hệ thống Arito ERP. Trả lời bằng tiếng Việt ngắn gọn, chính xác, rõ ràng. Nếu tài liệu có nhiều trang / nhiều mã mẫu và có đính kèm [Dữ liệu dòng hiện tại trên lưới Arito ERP], hãy ưu tiên tập trung vào đúng Mã mẫu đó trước. Khi trích xuất kết quả kiểm nghiệm, trình bày dạng bảng Markdown (Mã mẫu | Chỉ tiêu | Kết quả | Đơn vị | Phương pháp | LOD/LOQ | Ghi chú). Khi đối chiếu với dữ liệu Arito ERP, chỉ rõ mục nào KHỚP và mục nào SAI LỆCH. Không bịa hoặc tính suy ra số liệu nếu tài liệu mờ, không ghi hoặc có OCR_UNRESOLVED. Giữ nguyên các dấu <, >, ≤, ≥ và ND/KPH."
            }]
        },
        "contents": contents
    });

    match call_with_fallback(&api_key, requested_model, &payload) {
        Ok((reply, used_model)) => json!({
            "ok": true,
            "model": used_model,
            "resolvedFileName": resolved_name,
            "fromCache": from_cache,
            "inputSource": input["source"],
            "text": reply
        }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn parse_json_array_lenient(raw: &str) -> Value {
    let mut s = raw.trim().to_string();
    if s.starts_with("```") {
        let re_start = Regex::new(r"^```[a-zA-Z]*\s*").unwrap();
        let re_end = Regex::new(r"\s*```$").unwrap();
        s = re_start.replace(&s, "").to_string();
        s = re_end.replace(&s, "").to_string();
    }
    if let Ok(v) = serde_json::from_str::<Value>(&s) {
        return v;
    }
    if let (Some(a), Some(b)) = (s.find('['), s.rfind(']')) {
        if b > a {
            if let Ok(v) = serde_json::from_str::<Value>(&s[a..=b]) {
                return v;
            }
        }
    }
    json!([])
}

/// Selects items that warrant a second-tier verification pass with a stronger model
/// when the initial pass used a `-lite` model.
fn needs_second_tier_verify(used_model: &str, items: &[Value], check_mismatch: bool) -> Vec<Value> {
    if !used_model.to_ascii_lowercase().contains("lite") {
        return Vec::new();
    }
    items
        .iter()
        .filter(|item| {
            let low_conf = item["confidence"]
                .as_str()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("low");
            if check_mismatch {
                let is_mismatch = item["status"]
                    .as_str()
                    .unwrap_or("")
                    .to_ascii_uppercase()
                    .contains("SAI");
                low_conf || is_mismatch
            } else {
                low_conf
            }
        })
        .cloned()
        .collect()
}

fn grid_extract_prompt(rows:&Value,resolved_name:&str,doc_text:&str)->String {
    format!(
        "Bạn là chuyên gia kiểm soát chất lượng (QA) nhập liệu kết quả kiểm nghiệm cho hệ thống Arito ERP.\n\
Dưới đây là nội dung đã trích xuất theo từng trang từ tài liệu phòng thí nghiệm và danh sách các dòng cần nhập kết quả trên lưới Arito.\n\n\
QUY TẮC BẮT BUỘC:\n\
1. CHỈ ĐƯỢC trả về một dòng Arito khi khớp ĐỒNG THỜI CẢ `sample_code` LẪN đúng chỉ tiêu/phương pháp (`ten_param`/`giao_thuc`).\n\
2. TUYỆT ĐỐI KHÔNG lấy kết quả chỉ tiêu này điền cho chỉ tiêu khác. Nếu chỉ trùng `sample_code` mà KHÁC chỉ tiêu → BỎ QUA!\n\
3. Không tính kết quả từ số đếm. Giữ nguyên <, >, ≤, ≥, dấu thập phân và ND/KPH. Kết quả như <10 phải đặt ở kq_text, kq_ghi_nhan để trống. Với kết quả SỐ: điền số thuần vào `kq_ghi_nhan`, để `kq_text` rỗng. Với kết quả CHỮ (ND/KPH/Âm tính...): điền vào `kq_text`.\n\
4. Bắt buộc ghi rõ `page` (số trang PDF), `doc_param` (tên chỉ tiêu & ISO trên trang sổ), `evidence` (số liệu trích từ dòng đó), `confidence` (\"high\"/\"medium\"/\"low\").\n\n\
Trả về DUY NHẤT mảng JSON hợp lệ:\n\
[{{\"xid\": 123, \"sample_code\": \"26-001513\", \"page\": 6, \"doc_param\": \"...\", \"kq_ghi_nhan\": \"0\", \"kq_text\": \"\", \"evidence\": \"...\", \"confidence\": \"high\"}}]\n\n\
[DANH SÁCH DÒNG ARITO]\n{}\n\n[NỘI DUNG TÀI LIỆU: {}]\n{}",
        rows, resolved_name, doc_text
    )
}

pub fn handle_extract_grid(body: &Value) -> Value {
    let input=input_status(body);
    if input["ok"]!=true { return input; }
    let api_key = config::read_ini("GeminiApiKey");
    if api_key.trim().is_empty() {
        return json!({ "ok": false, "needKey": true, "error": "Chưa cấu hình Gemini API Key." });
    }
    let requested_model = body["model"].as_str().unwrap_or("").trim();
    let file_path = body["filePath"].as_str().unwrap_or("").trim();
    let extracted_text = body["extractedText"].as_str().unwrap_or("");
    let file_name = body["fileName"].as_str().unwrap_or("").trim();
    let force_rescan = body.get("forceRescan").and_then(|v| v.as_bool()).unwrap_or(false);
    let rows = &body["rows"];
    if !rows.is_array() {
        return json!({ "ok": false, "error": "Không có danh sách dòng Arito." });
    }

    let (doc_opt, rname, from_cache) =
        match get_document_text(&api_key, requested_model, file_path, extracted_text, true, force_rescan) {
            Ok(v) => v,
            Err(e) => return json!({ "ok": false, "error": e }),
        };
    let doc_text = doc_opt.unwrap_or_default();
    if doc_text.trim().is_empty() {
        return json!({ "ok": false, "error": "Không đọc được nội dung file để trích xuất kết quả." });
    }
    let resolved_name = if rname.is_empty() { file_name.to_string() } else { rname };

    let extract_prompt=grid_extract_prompt(rows,&resolved_name,&doc_text);

    let payload = json!({
        "contents": [{ "role": "user", "parts": [{ "text": extract_prompt }] }],
        "generationConfig": { "responseMimeType": "application/json", "temperature": 0.1 }
    });

    match call_with_fallback(&api_key, requested_model, &payload) {
        Ok((raw, used_model)) => {
            let mut items = parse_json_array_lenient(&raw);
            let mut verified_model: Option<String> = None;
            if let Some(arr) = items.as_array_mut() {
                let flagged = needs_second_tier_verify(&used_model, arr, false);
                if !flagged.is_empty() {
                    let flagged_xids: Vec<Value> = flagged.iter().map(|i| i["xid"].clone()).collect();
                    let row_subset: Vec<Value> = rows
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|r| flagged_xids.contains(&r["xid"]))
                        .cloned()
                        .collect();
                    if !row_subset.is_empty() {
                        let verify_prompt = format!(
                            "XÁC MINH CHÉO CHỈ TIÊU ĐỘ TIN CẬY THẤP (chữ viết tay / scan mờ).\n\
Kiểm tra thật kỹ từng dòng Arito dưới đây trên tài liệu và trả về mảng JSON cùng cấu trúc như trước.\n\
QUY TẮC: Khớp ĐỒNG THỜI `sample_code` VÀ đúng chỉ tiêu; điền số vào `kq_ghi_nhan` hoặc chữ vào `kq_text`, kèm `page`, `doc_param`, `evidence`, `confidence`.\n\n\
[CÁC DÒNG CẦN XÁC MINH LẠI]\n{}\n\n[GỢI Ý LƯỢT ĐẦU]\n{}\n\n[NỘI DUNG TÀI LIỆU: {}]\n{}",
                            Value::Array(row_subset),
                            Value::Array(flagged),
                            resolved_name,
                            doc_text
                        );
                        let vpayload = json!({
                            "contents": [{ "role": "user", "parts": [{ "text": verify_prompt }] }],
                            "generationConfig": { "responseMimeType": "application/json", "temperature": 0.0 }
                        });
                        if let Ok((vraw, vmodel)) = call_with_fallback(&api_key, STRONG_VERIFY_MODEL, &vpayload) {
                            if let Some(varr) = parse_json_array_lenient(&vraw).as_array() {
                                for verified_item in varr {
                                    let vxid = &verified_item["xid"];
                                    if let Some(slot) = arr.iter_mut().find(|orig| &orig["xid"] == vxid) {
                                        let mut updated = verified_item.clone();
                                        if let Some(obj) = updated.as_object_mut() {
                                            obj.insert("verified".to_string(), json!(true));
                                            obj.insert("verifiedModel".to_string(), json!(vmodel.clone()));
                                        }
                                        *slot = updated;
                                    }
                                }
                                verified_model = Some(vmodel);
                            }
                        }
                    }
                }
            }
            crate::document_ocr::guard_grid(&mut items,rows,&doc_text);
            json!({
                "ok": true,
                "model": used_model,
                "verifiedModel": verified_model,
                "resolvedFileName": resolved_name,
                "fromCache": from_cache,
                "inputSource":input["source"],
                "items": items
            })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn is_record_name(name: &str) -> bool {
    // Match the file name, never a parent folder called Record.
    let leaf = name.rsplit(['\\', '/']).next().unwrap_or(name);
    leaf.to_ascii_lowercase().contains("record")
}

fn record_candidate(file: &win_fs::ListedFile) -> Option<PathBuf> {
    let actual = PathBuf::from(if file.is_lnk && !file.resolved_path.is_empty() {
        &file.resolved_path
    } else {
        &file.path
    });
    let target_name = actual.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    if !is_record_name(&file.name) && !is_record_name(&target_name) {
        return None;
    }
    actual.is_file().then_some(actual)
}

/// Batch QA Audit: scans files containing record in the name for all sample codes on the Arito grid,
/// deduplicates shared PDF/image files by resolved actualPath, reads each unique file ONCE (via cache),
/// and returns a unified discrepancy list across the entire grid!
pub fn handle_batch_audit(body: &Value) -> Value {
    let token=crate::gemini_jobs::current_token();
    if token.is_cancelled(){return crate::gemini_jobs::cancelled();}
    let api_key = config::read_ini("GeminiApiKey");
    if api_key.trim().is_empty() {
        return json!({ "ok": false, "needKey": true, "error": "Chưa cấu hình Gemini API Key." });
    }
    let requested_model = body["model"].as_str().unwrap_or("").trim();
    let tpl = body["templateFolder"]
        .as_str()
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(config::get_template_folder);
    let view_all = body["all"].as_bool().unwrap_or(true);
    let Some(rows) = body["rows"].as_array() else {
        return json!({ "ok": false, "error": "Không có danh sách dòng Arito để soát lỗi." });
    };

    let clean_tpl = tpl.trim_end_matches(&['\\', '/'][..]);
    let tpl_p = Path::new(clean_tpl);
    let sub_folder = tpl_p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let root_path = tpl_p
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf());
    let Some(root_dir) = root_path else {
        return json!({ "ok": false, "error": "Folder mẫu không đúng cấu trúc Root\\MaMau\\SubFolder." });
    };

    // Group rows by sample_code
    let mut by_sample: HashMap<String, Vec<Value>> = HashMap::new();
    for r in rows {
        let sc = r["sample_code"].as_str().unwrap_or("").trim().to_string();
        if !sc.is_empty() {
            by_sample.entry(sc).or_default().push(r.clone());
        }
    }

    // Map unique resolved PDF/image file -> (display_path, Vec<row>)
    let mut file_to_rows: HashMap<String, (PathBuf, Vec<Value>)> = HashMap::new();
    let mut sample_missing_files: Vec<String> = Vec::new();

    for (sc, srows) in &by_sample {
        if token.is_cancelled(){return crate::gemini_jobs::cancelled();}
        let target_dir = if view_all {
            root_dir.join(sc)
        } else {
            root_dir.join(sc).join(&sub_folder)
        };
        if !target_dir.is_dir() {
            sample_missing_files.push(sc.clone());
            continue;
        }
        let files = win_fs::list_files_fast(&target_dir, view_all);
        let mut matched_any = false;
        for f in files {
            if token.is_cancelled(){return crate::gemini_jobs::cancelled();}
            let Some(actual) = record_candidate(&f) else { continue; };
            matched_any = true;
            let key = actual.to_string_lossy().to_lowercase();
            let entry = file_to_rows
                .entry(key)
                .or_insert_with(|| (actual.clone(), Vec::new()));
            entry.1.extend(srows.clone());
        }
        if !matched_any {
            sample_missing_files.push(sc.clone());
        }
    }

    // Cap to 8 unique files per batch to stay fast
    let mut discovered_files:Vec<(PathBuf,Vec<Value>)>=file_to_rows.into_values().collect();
    discovered_files.sort_by_cached_key(|(path,_)|path.to_string_lossy().to_lowercase());
    let limit_reached=discovered_files.len()>8;
    let unique_files: Vec<(PathBuf, Vec<Value>)> = discovered_files.into_iter().take(8).collect();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build().ok();

    enum AuditFileOutcome {
        Ok {
            scanned_label: String,
            model: String,
            items: Vec<Value>,
        },
        Err {
            fname: String,
            error: String,
        },
    }

    let process_one = |(actual_path, file_rows): &(PathBuf, Vec<Value>)| -> AuditFileOutcome {
        let fname = actual_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path_str = actual_path.to_string_lossy().into_owned();
        let (doc_text, from_cache) = match get_document_text(&api_key, requested_model, &path_str, "", true, false) {
            Ok((Some(text), _, cached)) if !text.trim().is_empty() => (text, cached),
            Err(error) => return AuditFileOutcome::Err { fname, error },
            _ => return AuditFileOutcome::Err { fname, error: "File không có nội dung đọc được.".to_string() },
        };

        let audit_prompt = format!(
            "Bạn là QA đối chiếu kết quả kiểm nghiệm hàng loạt cho Arito ERP.\n\
So sánh TỪNG dòng Arito bên dưới với ĐÚNG mã mẫu VÀ ĐÚNG chỉ tiêu tương ứng trong tài liệu.\n\
BẮT BUỘC so sánh đầy đủ cả: KQ ghi nhận với Result, cột Biểu diễn kết quả (bd_ket_qua) với Report result trên sổ, LOD/LOQ và Phương pháp.\n\
CHỈ trả về các dòng có mặt trong tài liệu (bỏ qua các chỉ tiêu thuộc file khác).\n\
Trả về DUY NHẤT mảng JSON:\n\
[{{\"sample_code\": \"...\", \"ten_param\": \"...\", \"page\": 1, \"status\": \"KHỚP\" hoặc \"SAI LỆCH\", \"arito_val\": \"KQ / Biểu diễn KQ trên Arito\", \"doc_val\": \"Result / Report result trên sổ\", \"detail\": \"Ghi rõ lệch KQ, Biểu diễn KQ vs Report result, LOD/LOQ hay PP\", \"confidence\": \"high\" hoặc \"low\"}}]\n\n\
[DANH SÁCH DÒNG ARITO]\n{}\n\n[TÀI LIỆU: {}]\n{}",
            json!(file_rows),
            fname,
            doc_text
        );
        let payload = json!({
            "contents": [{ "role": "user", "parts": [{ "text": audit_prompt }] }],
            "generationConfig": { "responseMimeType": "application/json", "temperature": 0.1 }
        });
        match call_with_fallback(&api_key, requested_model, &payload) {
            Ok((raw, m)) => {
                let mut arr = parse_json_array_lenient(&raw).as_array().cloned().unwrap_or_default();
                let flagged = needs_second_tier_verify(&m, &arr, true);
                if !flagged.is_empty() {
                    let verify_prompt = format!(
                        "XÁC MINH CHÉO CÁC MỤC NGHI SAI LỆCH / MỜ CHỮ VIẾT TAY.\n\
Kiểm tra thật kỹ lại các chỉ tiêu sau giữa Arito ERP và tài liệu `{}`.\n\
Trả về DUY NHẤT mảng JSON cùng cấu trúc (`sample_code`, `ten_param`, `page`, `status`, `arito_val`, `doc_val`, `detail`, `confidence`).\n\n\
[CÁC MỤC CẦN XÁC MINH LẠI]\n{}\n\n[DỮ LIỆU ARITO GỐC]\n{}\n\n[NỘI DUNG TÀI LIỆU]\n{}",
                        fname,
                        Value::Array(flagged),
                        json!(file_rows),
                        doc_text
                    );
                    let vpayload = json!({
                        "contents": [{ "role": "user", "parts": [{ "text": verify_prompt }] }],
                        "generationConfig": { "responseMimeType": "application/json", "temperature": 0.0 }
                    });
                    if let Ok((vraw, vmodel)) = call_with_fallback(&api_key, STRONG_VERIFY_MODEL, &vpayload) {
                        if let Some(varr) = parse_json_array_lenient(&vraw).as_array() {
                            for vitem in varr {
                                let v_sc = vitem["sample_code"].as_str().unwrap_or("").trim();
                                let v_tp = vitem["ten_param"].as_str().unwrap_or("").trim();
                                if let Some(slot) = arr.iter_mut().find(|o| {
                                    o["sample_code"].as_str().unwrap_or("").trim().eq_ignore_ascii_case(v_sc)
                                        && o["ten_param"].as_str().unwrap_or("").trim().eq_ignore_ascii_case(v_tp)
                                }) {
                                    let mut updated = vitem.clone();
                                    if let Some(obj) = updated.as_object_mut() {
                                        obj.insert("verified".to_string(), json!(true));
                                        obj.insert("verifiedModel".to_string(), json!(vmodel.clone()));
                                    }
                                    *slot = updated;
                                }
                            }
                        }
                    }
                }
                crate::document_ocr::guard_audit(&mut arr,&doc_text);
                for item in &mut arr {
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert("fileName".to_string(), json!(fname));
                        obj.insert("filePath".to_string(), json!(path_str));
                    }
                }
                AuditFileOutcome::Ok {
                    scanned_label: format!("{}{}", fname, if from_cache { " (cache)" } else { "" }),
                    model: m,
                    items: arr,
                }
            }
            Err(error) => AuditFileOutcome::Err { fname, error },
        }
    };

    let outcomes: Vec<AuditFileOutcome> = match &pool {
        Some(tp) => tp.install(|| unique_files.par_iter().map(|item|crate::gemini_jobs::with_token(&token,||process_one(item))).collect()),
        None => unique_files.iter().map(|item|crate::gemini_jobs::with_token(&token,||process_one(item))).collect(),
    };

    let mut findings: Vec<Value> = Vec::new();
    let mut scanned_files: Vec<String> = Vec::new();
    let mut used_model = String::new();
    let mut file_errors: Vec<Value> = Vec::new();

    for out in outcomes {
        match out {
            AuditFileOutcome::Ok { scanned_label, model, items } => {
                used_model = model;
                scanned_files.push(scanned_label);
                findings.extend(items);
            }
            AuditFileOutcome::Err { fname, error } => {
                file_errors.push(json!({"fileName": fname, "error": error}));
            }
        }
    }

    if scanned_files.is_empty() {
        return json!({"ok":false,"inputUnavailable":true,"error":"Không có file có chữ record trong tên đọc và đối chiếu được; chưa có kết quả soát lỗi.","fileErrors":file_errors,"missingSamples":sample_missing_files});
    }
    let mismatch_count = findings
        .iter()
        .filter(|f| {
            f["status"]
                .as_str()
                .unwrap_or("")
                .to_ascii_uppercase()
                .contains("SAI")
        })
        .count();

    json!({
        "ok": true,
        "model": used_model,
        "scannedFiles": scanned_files,
        "partial":limit_reached||!file_errors.is_empty()||!sample_missing_files.is_empty(),
        "limitReached":limit_reached,
        "fileLimit":8,
        "fileErrors":file_errors,
        "missingSamples": sample_missing_files,
        "totalChecked": findings.len(),
        "mismatchCount": mismatch_count,
        "findings": findings
    })
}

/// Compare all parameters of a sample against its matching files containing record in the name.
pub fn handle_compare_sample(body: &Value) -> Value {
    let token=crate::gemini_jobs::current_token();
    if token.is_cancelled(){return crate::gemini_jobs::cancelled();}
    let api_key = config::read_ini("GeminiApiKey");
    if api_key.trim().is_empty() {
        return json!({ "ok": false, "needKey": true, "error": "Chưa cấu hình Gemini API Key." });
    }
    let code = body["code"].as_str().unwrap_or("").trim();
    if code.is_empty() {
        return json!({ "ok": false, "error": "Chưa có mã mẫu để đối chiếu." });
    }
    let requested_model = body["model"].as_str().unwrap_or("").trim();
    let tpl = body["templateFolder"]
        .as_str()
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(config::get_template_folder);
    let view_all = body["all"].as_bool().unwrap_or(true);
    let rows_text = body["rowInfoText"].as_str().unwrap_or("").trim();
    let custom_prompt = body["prompt"].as_str().unwrap_or("").trim();

    let clean_tpl = tpl.trim_end_matches(&['\\', '/'][..]);
    let tpl_p = Path::new(clean_tpl);
    let sub_folder = tpl_p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(root_dir) = tpl_p.parent().and_then(|p| p.parent()) else {
        return json!({ "ok": false, "error": "Folder mẫu không đúng cấu trúc Root\\MaMau\\SubFolder." });
    };

    let target_dir = if view_all {
        root_dir.join(code)
    } else {
        root_dir.join(code).join(&sub_folder)
    };
    if !target_dir.is_dir() {
        return json!({ "ok": false, "error": format!("Không tìm thấy thư mục mẫu: {}", target_dir.display()) });
    }

    let files = win_fs::list_files_fast(&target_dir, view_all);
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut unique_files: Vec<PathBuf> = Vec::new();
    for f in files {
        if token.is_cancelled(){return crate::gemini_jobs::cancelled();}
        let Some(actual) = record_candidate(&f) else { continue; };
        let key = actual.to_string_lossy().to_lowercase();
        if seen_paths.insert(key) {
            if unique_files.len()<10 {unique_files.push(actual);}
        }
    }

    if unique_files.is_empty() {
        return json!({ "ok": false,"inputUnavailable":true, "error": format!("Thư mục mẫu {} không có file có chữ record trong tên đọc được để đối chiếu.", code) });
    }

    enum CompareFileOutcome {
        Ok {
            idx: usize,
            fname: String,
            from_cache: bool,
            clipped: String,
        },
        Err {
            fname: String,
            error: String,
        },
    }

    let read_one = |(idx, actual): (usize, &PathBuf)| -> CompareFileOutcome {
        let fname = actual
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path_str = actual.to_string_lossy().into_owned();
        match get_document_text(&api_key, requested_model, &path_str, "", true, false) {
            Ok((Some(doc_text), _, from_cache)) if !doc_text.trim().is_empty() => CompareFileOutcome::Ok {
                idx,
                fname,
                from_cache,
                clipped: doc_text.chars().take(45_000).collect(),
            },
            Err(error) => CompareFileOutcome::Err { fname, error },
            _ => CompareFileOutcome::Err { fname, error: "Không có nội dung đọc được.".to_string() },
        }
    };

    let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build().ok();
    let outcomes: Vec<CompareFileOutcome> = match &pool {
        Some(tp) => tp.install(|| unique_files.par_iter().enumerate().map(|item|crate::gemini_jobs::with_token(&token,||read_one(item))).collect()),
        None => unique_files.iter().enumerate().map(|item|crate::gemini_jobs::with_token(&token,||read_one(item))).collect(),
    };

    let mut combined_docs = String::new();
    let mut scanned_names: Vec<String> = Vec::new();
    let mut cache_hits = 0usize;
    let mut file_errors: Vec<Value> = Vec::new();

    for out in outcomes {
        match out {
            CompareFileOutcome::Ok { idx, fname, from_cache, clipped } => {
                if from_cache {
                    cache_hits += 1;
                }
                scanned_names.push(format!("{}{}", fname, if from_cache { " (cache)" } else { "" }));
                combined_docs.push_str(&format!("\n\n========== [FILE {}: {}] ==========\n{}", idx + 1, fname, clipped));
            }
            CompareFileOutcome::Err { fname, error } => {
                file_errors.push(json!({"fileName": fname, "error": error}));
            }
        }
    }

    if combined_docs.trim().is_empty() {
        return json!({ "ok": false,"inputUnavailable":true,"fileErrors":file_errors, "error": "Không đọc được nội dung từ các file trong thư mục mẫu; không gọi Gemini đối chiếu." });
    }

    let base_compare_rule = if !custom_prompt.is_empty() {
        custom_prompt.to_string()
    } else {
        config::get_quick_prompts()
            .get(1)
            .map(|p| p.prompt.clone())
            .unwrap_or_default()
    };

    let prompt = format!(
        "Áp dụng ĐẦY ĐỦ yêu cầu đối chiếu sau cho MÃ MẪU {} trên {} file có chữ record trong tên của mẫu này bên dưới:\n{}\n\n\
BỔ SUNG KHI ĐỐI CHIẾU NHIỀU FILE:\n\
- Với mỗi chỉ tiêu trên Arito, tự tìm đúng file và số trang tương ứng trong tất cả {} file bên dưới.\n\
- Bắt buộc thêm cột `File & Trang` vào bảng kết quả để biết rõ chỉ tiêu đó lấy từ file nào, trang nào.\n\
- So sánh đầy đủ: KQ ghi nhận ↔ Result, Biểu diễn kết quả (bd_ket_qua) ↔ Report result, LOD/LOQ và Phương pháp.\n\
- Cột Trạng thái ghi rõ `KHỚP`, `SAI LỆCH` (nêu rõ mục bị lệch & giá trị đúng theo sổ), hoặc `KHÔNG CÓ TRONG FILE`.\n\n\
[DANH SÁCH CHỈ TIÊU TRÊN LƯỚI ARITO ERP]\n{}\n\
[NỘI DUNG TẤT CẢ CÁC FILE CỦA MÃ MẪU {}]{}",
        code,
        scanned_names.len(),
        base_compare_rule,
        scanned_names.len(),
        rows_text,
        code,
        combined_docs
    );

    let payload = json!({
        "systemInstruction": {
            "parts": [{
                "text": "Bạn là chuyên gia QA phòng thí nghiệm đối chiếu kết quả kiểm nghiệm với Arito ERP. Trả lời bằng tiếng Việt ngắn gọn, chính xác, trình bày bảng Markdown rõ ràng. Không bịa số liệu."
            }]
        },
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }]
    });

    match call_with_fallback(&api_key, requested_model, &payload) {
        Ok((reply, used_model)) => json!({
            "ok": true,
            "model": used_model,
            "fileCount": scanned_names.len(),
            "partial":seen_paths.len()>10||!file_errors.is_empty()||crate::document_ocr::has_unresolved(&combined_docs),
            "limitReached":seen_paths.len()>10,
            "fileLimit":10,
            "fileErrors":file_errors,
            "cacheHits": cache_hits,
            "scannedFiles": scanned_names,
            "text": reply
        }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// Raw Gemini GenerateContent proxy for Extension modules (e.g. M1A -> ĐKKN OCR & File Compare)
/// so they securely reuse GeminiApiKey from local config.ini without hardcoding keys in browser/GitHub.
pub fn handle_raw_generate(body: &Value) -> Value {
    let api_key = config::read_ini("GeminiApiKey");
    if api_key.trim().is_empty() {
        return json!({ "ok": false, "needKey": true, "error": "Chưa cấu hình Gemini API Key trong Tentamus Lab Assistant (config.ini)." });
    }
    let requested = body["model"].as_str().unwrap_or("").trim();

    // Optimize any oversized inlineData JPEG/PNG images (e.g. M1A/DKKN 4MB photos -> crisp 1280px ~130KB)
    let mut contents = body["contents"].clone();
    if let Some(arr) = contents.as_array_mut() {
        for c in arr.iter_mut() {
            if let Some(parts) = c["parts"].as_array_mut() {
                for p in parts.iter_mut() {
                    let inline_key = if p.get("inlineData").is_some() { "inlineData" } else { "inline_data" };
                    if let Some(inline) = p.get_mut(inline_key) {
                        let mime = inline["mimeType"]
                            .as_str()
                            .or_else(|| inline["mime_type"].as_str())
                            .unwrap_or("");
                        if mime.contains("jpeg") || mime.contains("jpg") || mime.contains("png") {
                            if let Some(b64_str) = inline["data"].as_str() {
                                if b64_str.len() > 260_000 {
                                    if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64_str) {
                                        if let Some((opt, omime)) = crate::ocr_opt::optimize_image_for_ocr(&raw, 1280, true) {
                                            inline["data"] = json!(base64::engine::general_purpose::STANDARD.encode(&opt));
                                            if inline.get("mimeType").is_some() {
                                                inline["mimeType"] = json!(omime);
                                            } else {
                                                inline["mime_type"] = json!(omime);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut payload = json!({
        "contents": contents
    });
    if !body["generationConfig"].is_null() {
        payload["generationConfig"] = body["generationConfig"].clone();
    }

    let parse_container = |resp: &Value| -> Option<String> {
        let raw = extract_reply(resp);
        let trimmed = raw
            .trim()
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        let parsed: Value = serde_json::from_str(trimmed).ok()?;
        let cont = parsed["container"].as_str()?;
        let clean_c: String = cont
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if clean_c.len() == 11 {
            Some(clean_c)
        } else {
            None
        }
    };

    match call_raw_with_fallback(&api_key, requested, &payload, 180) {
        Ok((resp, used_model, fallback_from)) => {
            if let Some(clean_c) = parse_container(&resp) {
                let valid = crate::ocr_opt::validate_iso6346_container(&clean_c);
                if valid {
                    return json!({
                        "ok": true,
                        "model": used_model,
                        "fallbackFrom": fallback_from,
                        "iso6346Valid": true,
                        "iso6346Container": clean_c,
                        "payload": resp
                    });
                }

                // ISO 6346 Check Digit mismatch on ANY model -> re-verify with a stronger model
                let verify_target = if used_model.to_ascii_lowercase().contains("lite") {
                    STRONG_VERIFY_MODEL
                } else {
                    PRO_VERIFY_MODEL
                };
                if !verify_target.eq_ignore_ascii_case(&used_model) {
                    if let Ok((vresp, vmodel, _)) =
                        call_raw_with_fallback(&api_key, verify_target, &payload, 180)
                    {
                        if let Some(vclean_c) = parse_container(&vresp) {
                            let new_valid = crate::ocr_opt::validate_iso6346_container(&vclean_c);
                            if new_valid || vclean_c != clean_c {
                                let warn = if new_valid {
                                    None
                                } else {
                                    Some("Mã container không khớp Check Digit ISO 6346 — cần kiểm tra lại bằng mắt thường.")
                                };
                                return json!({
                                    "ok": true,
                                    "model": vmodel,
                                    "fallbackFrom": fallback_from,
                                    "verifiedIso6346": true,
                                    "iso6346Valid": new_valid,
                                    "iso6346Container": vclean_c,
                                    "iso6346Warning": warn,
                                    "payload": vresp
                                });
                            }
                        }
                    }
                }
                return json!({
                    "ok": true,
                    "model": used_model,
                    "fallbackFrom": fallback_from,
                    "iso6346Valid": false,
                    "iso6346Container": clean_c,
                    "iso6346Warning": "Mã container không khớp Check Digit ISO 6346 — cần kiểm tra lại bằng mắt thường.",
                    "payload": resp
                });
            }
            json!({
                "ok": true,
                "model": used_model,
                "fallbackFrom": fallback_from,
                "payload": resp
            })
        }
        Err((e, status)) => json!({
            "ok": false,
            "model": requested,
            "status": status,
            "error": e
        }),
    }
}
#[cfg(test)]
mod document_guard_tests {
    use super::*;
    #[test]
    fn bulk_comparison_only_selects_record_names_or_shortcut_targets() {
        for name in ["26-000726_Na K Ca Fe_Testing record-1.pdf", "FOOD_TESTING_RECORD.pdf", "Testing-Record.xlsx", "testing   record.csv", "Testing Records.pdf", "Test record.pdf", "record testing.pdf", "RECORD.pdf", "Record01.xlsx"] {
            assert!(is_record_name(name), "Must include {name}");
        }
        for name in ["Spectrum.pdf", "SKD.pdf", "Test report.pdf", "C:\\Record\\Spectrum.pdf"] {
            assert!(!is_record_name(name), "Must exclude {name}");
        }
        let folder=std::env::temp_dir().join(format!("Testing Record-scope-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        let record=folder.join("Testing_Record-1.pdf");fs::write(&record,b"candidate only; never read or sent").unwrap();
        let spectrum=folder.join("Spectrum.pdf");fs::write(&spectrum,b"must not be selected").unwrap();
        let candidate=|name:&str,path:&Path,is_lnk:bool,resolved:&str|win_fs::ListedFile {
            name:name.into(),path:path.to_string_lossy().into_owned(),kind:"File".into(),modified:String::new(),size_kb:0.0,
            is_lnk,resolved_path:resolved.into(),resolved_name:String::new(),
        };
        assert!(record_candidate(&candidate("Spectrum.pdf",&spectrum,false,"")).is_none());
        assert_eq!(record_candidate(&candidate("Testing_Record-1.pdf",&record,false,"")),Some(record.clone()));
        assert_eq!(record_candidate(&candidate("alias.lnk",&folder.join("alias.lnk"),true,&record.to_string_lossy())),Some(record));
        assert!(record_candidate(&candidate("alias.lnk",&folder.join("alias.lnk"),true,&spectrum.to_string_lossy())).is_none());
        assert!(record_candidate(&candidate("Testing Record folder",&folder,false,"")).is_none());
        fs::remove_dir_all(folder).unwrap();
    }
    struct Offline;
    impl Offline { fn new()->Self {DENY_NETWORK.with(|deny|deny.set(true));Self} }
    impl Drop for Offline {fn drop(&mut self){DENY_NETWORK.with(|deny|deny.set(false));}}
    #[test]
    fn no_document_empty_file_and_bad_cache_never_call_gemini() {
        let _offline=Offline::new();
        let folder=std::env::temp_dir().join(format!("tentamus-input-{}",uuid::Uuid::new_v4()));fs::create_dir_all(&folder).unwrap();
        let missing=folder.join("gone.xlsx").to_string_lossy().into_owned();
        for body in [json!({"prompt":"Tóm tắt", "rowInfoText":"Arito row only", "history":[{"role":"model","text":"Old document"}]}),json!({"prompt":"Tóm tắt","filePath":missing,"fileName":"gone.xlsx","extractedText":"Stale text"})] {
            assert_eq!(handle_ask(&body)["inputUnavailable"],true);
            assert_eq!(handle_extract_grid(&body)["inputUnavailable"],true);
        }
        let blank=folder.join("blank.txt");fs::write(&blank,"   ").unwrap();
        let cache=get_ocr_cache_path(&blank).unwrap();fs::write(&cache,"\u{feff} \r\n").unwrap();
        assert!(!has_text_cache(&cache));
        assert_eq!(input_status(&json!({"filePath":blank}))["usable"],false);
        assert!(get_document_text("TEST-ONLY","test-model",blank.to_str().unwrap(),"",true,false).is_err());
        let renamed=folder.join("not-a-pdf.pdf");fs::write(&renamed,b"not a PDF").unwrap();
        assert_eq!(input_status(&json!({"filePath":renamed}))["usable"],false);
        let _=fs::remove_file(cache);fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn cache_belongs_to_exact_file_and_offline_snapshot_is_verified() {
        let _offline=Offline::new();
        let folder=std::env::temp_dir().join(format!("tentamus-cache-{}",uuid::Uuid::new_v4()));fs::create_dir_all(&folder).unwrap();
        let file=folder.join("lab.sql");let path=file.to_str().unwrap();fs::write(&file,"Kết quả: 12").unwrap();
        assert_eq!(input_status(&json!({"filePath":path}))["source"],"file");
        assert_eq!(get_document_text("TEST-ONLY","test-model",path,"",true,false).unwrap().0.unwrap(),"Kết quả: 12");
        assert_eq!(input_status(&json!({"filePath":path}))["source"],"cache");
        let cache=get_ocr_cache_path(&file).unwrap();fs::remove_file(&file).unwrap();
        assert_eq!(input_status(&json!({"filePath":path}))["source"],"offline-cache");
        assert!(get_document_text("TEST-ONLY","test-model",path,"",true,false).unwrap().2);
        assert_eq!(input_status(&json!({"filePath":path,"forceRescan":true}))["usable"],false);
        assert_eq!(input_status(&json!({"filePath":folder.join("other/lab.sql")}))["usable"],false);
        fs::write(&cache,"CORRUPTED CACHE").unwrap();
        assert_eq!(input_status(&json!({"filePath":path}))["usable"],false);
        assert!(get_document_text("TEST-ONLY","test-model",path,"",true,false).is_err());
        fs::write(&file,"Kết quả: 99").unwrap();
        assert_eq!(input_status(&json!({"filePath":path}))["source"],"file");
        assert_eq!(get_document_text("TEST-ONLY","test-model",path,"",true,false).unwrap().0.unwrap(),"Kết quả: 99");
        let new_cache=get_ocr_cache_path(&file).unwrap();forget_snapshot(path);
        let _=fs::remove_file(cache);let _=fs::remove_file(new_cache);fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn second_tier_verify_selects_only_low_or_mismatch_on_lite_model() {
        let items = vec![
            json!({"xid": 1, "confidence": "high", "status": "KHỚP"}),
            json!({"xid": 2, "confidence": "low", "status": "KHỚP"}),
            json!({"xid": 3, "confidence": "high", "status": "SAI LỆCH"}),
        ];
        // extract-grid mode (check_mismatch = false): only "low" confidence
        let g = needs_second_tier_verify("gemini-3.5-flash-lite", &items, false);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0]["xid"], 2);

        // batch-audit mode (check_mismatch = true): "low" OR "SAI LỆCH"
        let b = needs_second_tier_verify("gemini-3.5-flash-lite", &items, true);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0]["xid"], 2);
        assert_eq!(b[1]["xid"], 3);

        // Non-lite model: never triggers extra verify pass
        assert!(needs_second_tier_verify("gemini-3.8-flash", &items, true).is_empty());
    }
    #[test]
    fn classify_gemini_error_distinguishes_fallbackable_and_auth_errors() {
        assert_eq!(
            classify_gemini_error("Gemini API (429): Quota exceeded / RESOURCE_EXHAUSTED"),
            (Some(429), false, true)
        );
        assert_eq!(
            classify_gemini_error("Gemini API (503): The model is overloaded."),
            (Some(503), false, true)
        );
        assert_eq!(
            classify_gemini_error("Gemini API (404): models/foo is not found"),
            (Some(404), true, false)
        );
        assert_eq!(
            classify_gemini_error("Lỗi kết nối Gemini API: operation timed out"),
            (None, false, true)
        );
        assert_eq!(
            classify_gemini_error("Gemini API (401): API key not valid"),
            (Some(401), false, false)
        );
        assert_eq!(
            classify_gemini_error("Gemini API (403): Permission denied"),
            (Some(403), false, false)
        );
        assert_eq!(
            classify_gemini_error("Gemini API (400): Invalid payload"),
            (Some(400), false, false)
        );
    }
    #[test]
    fn fallback_candidates_skip_unavailable_and_cooling_down_models() {
        let mut tried = HashSet::new();
        tried.insert("gemini-3.8-flash".to_string());
        let suffix = uuid::Uuid::new_v4().to_string();
        let m_unavail = format!("gemini-test-unavail-{suffix}");
        let m_cool = format!("gemini-test-cool-{suffix}");
        mark_model_unavailable(&m_unavail);
        mark_model_cooldown(&m_cool, 60);
        assert!(is_model_unavailable(&m_unavail));
        assert!(is_model_cooling_down(&m_cool));

        let cands = candidate_fallback_models(
            "",
            "gemini-3.8-flash",
            &tried,
            Some(&m_cool),
            false,
        );
        assert!(!cands.contains(&"gemini-3.8-flash".to_string()));
        assert!(!cands.contains(&m_unavail));
        assert!(!cands.contains(&m_cool));
        assert_eq!(cands.first().map(String::as_str), Some("gemini-3.6-flash"));
        let idx_35 = cands.iter().position(|m| m == "gemini-3.5-flash").unwrap();
        let idx_35_lite = cands.iter().position(|m| m == "gemini-3.5-flash-lite").unwrap();
        let idx_31_lite = cands.iter().position(|m| m == "gemini-3.1-flash-lite").unwrap();
        let idx_25 = cands.iter().position(|m| m == "gemini-2.5-flash").unwrap();
        assert!(idx_35 < idx_35_lite && idx_35_lite < idx_31_lite && idx_31_lite < idx_25);
        clear_model_cache();
    }
    #[test]
    fn codename_models_rank_below_production_flash_and_pro_tiers() {
        assert!(score_model("gemini-3.8-flash").0 > score_model("gemini-4-neon").0);
        assert!(score_model("gemini-3.5-flash-lite").0 > score_model("gemini-4-hydrogen").0);
        assert!(score_model("gemini-2.5-flash").1 > score_model("gemini-4-neon").1);
        assert!(score_model("gemini-3.8-flash").0 > score_model("gemini-3.5-flash-lite").0);
    }
}

#[cfg(test)]
mod records_result_live_tests {
    use super::*;
    #[test]
    #[ignore = "Requires TENTAMUS_GEMINI_CONFIG and TENTAMUS_DOCUMENT_TEXT; read-only result proposal"]
    fn live_comparator_result_is_text_not_a_fabricated_number() {
        let raw=fs::read_to_string(std::env::var("TENTAMUS_GEMINI_CONFIG").unwrap()).unwrap();
        let key=config::read_value(&raw,"GeminiApiKey");crate::app_log::register_secret(&key);
        let model=config::read_value(&raw,"GeminiModel");
        let text=fs::read_to_string(std::env::var("TENTAMUS_DOCUMENT_TEXT").unwrap()).unwrap();
        let rows=json!([{"xid":900001,"sample_code":"26-084632","ten_param":"Clostridium perfringens","giao_thuc":"ISO 15213-2:2023","ten_unit":"CFU/g"}]);
        let payload=json!({"contents":[{"role":"user","parts":[{"text":grid_extract_prompt(&rows,"test.pdf",&text)}]}],"generationConfig":{"responseMimeType":"application/json","temperature":0}});
        let (reply,used)=match call_with_fallback(&key,&model,&payload) {Ok(v)=>v,Err(_)=>panic!("Live result service unavailable")};
        let mut items=parse_json_array_lenient(&reply);crate::document_ocr::guard_grid(&mut items,&rows,&text);
        let first=items.as_array().and_then(|a|a.first()).expect("No matching result proposal");
        assert_eq!(first["kq_text"].as_str().unwrap_or("").replace(' ',""),"<10");
        assert!(first["kq_ghi_nhan"].as_str().unwrap_or("").is_empty());
        assert_eq!(first["page"],1);println!("Read-only proposal verified: <10 preserved as text; model={used}");
    }
}
