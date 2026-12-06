//! ISO/IEC 17025 Raw Observations Viewer ("Xem quan trắc gốc")
//! Multi-folder read-only discovery, sample code/ID filtering, QA integrity flags,
//! completeness summary, and on-demand SHA-256 verification.

use crate::{
    app_log, config, folder_scan, rustyfiles,
    scan_jobs::Jobs,
    scan_task::Cancellation,
    win_fs,
};
use chrono::{DateTime, Local, SecondsFormat};
use parking_lot::Mutex;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        OnceLock,
    },
    time::UNIX_EPOCH,
};

pub const KEY: &str = "RawObservationSources";
const MAX_SOURCES: usize = 50;
const MAX_QUERIES: usize = 50;
const MAX_SCANNED_FILES_PER_SOURCE: usize = 100_000;
const MAX_HASH_FILES: usize = 200;
const MAX_HASH_FILE_BYTES: u64 = 200 * 1024 * 1024;
const ALLOWED_CATEGORIES: &[&str] = &[
    "raw_record",
    "instrument",
    "calculation",
    "photo",
    "report",
    "request",
    "other",
];
const ALLOWED_SCAN_MODES: &[&str] = &["recursive", "sample_folder", "top_only"];

static SOURCE_LOCK: Mutex<()> = Mutex::new(());
static JOBS: OnceLock<Jobs> = OnceLock::new();

pub fn has_active() -> bool {
    jobs().has_active()
}

fn jobs() -> &'static Jobs {
    JOBS.get_or_init(Jobs::default)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceFolder {
    pub id: String,
    pub label: String,
    pub path: String,
    pub category: String,
    pub scan_mode: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawObsFileItem {
    pub source_id: String,
    pub source_label: String,
    pub iso_category: String,
    pub name: String,
    pub path: String,
    pub rel_path: String,
    pub ext: String,
    pub ext_group: String,
    pub size_bytes: u64,
    #[serde(rename = "sizeKB")]
    pub size_kb: f64,
    pub modified_ms: i64,
    pub modified: String,
    pub created_ms: i64,
    pub created: String,
    pub readonly: bool,
    pub is_lnk: bool,
    pub resolved_path: String,
    pub resolved_name: String,
    pub broken_link: bool,
    pub match_in: String,
    pub matched_queries: Vec<String>,
    pub qa_flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceScanSummary {
    source_id: String,
    label: String,
    path: String,
    category: String,
    scan_mode: String,
    status: String,
    error: Option<String>,
    matched_count: usize,
    #[serde(rename = "totalSizeKB")]
    total_size_kb: f64,
    scanned_files: usize,
    scanned_dirs: usize,
    truncated: bool,
}

pub fn defaults() -> Vec<SourceFolder> {
    let tpl = config::get_template_folder();
    let clean = tpl.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    if !clean.is_empty() {
        if let Some(root) = Path::new(clean).parent().and_then(Path::parent) {
            if !root.as_os_str().is_empty() {
                return vec![SourceFolder {
                    id: "default-sample-root".to_string(),
                    label: "Kho hồ sơ mẫu (Mặc định)".to_string(),
                    path: root.to_string_lossy().into_owned(),
                    category: "raw_record".to_string(),
                    scan_mode: "sample_folder".to_string(),
                    enabled: true,
                }];
            }
        }
    }
    vec![]
}

fn validate_single_line(s: &str, field: &str, max_len: usize) -> Result<String, String> {
    if s.contains('\0') || s.contains('\r') || s.contains('\n') {
        return Err(format!("{field} chứa ký tự xuống dòng hoặc null không hợp lệ."));
    }
    if s.len() > max_len {
        return Err(format!("{field} quá dài (tối đa {max_len} ký tự)."));
    }
    Ok(s.to_string())
}

pub fn validate(value: &Value) -> Result<Vec<SourceFolder>, String> {
    let arr = value
        .as_array()
        .ok_or_else(|| "Danh sách thư mục quan trắc phải là mảng JSON.".to_string())?;
    if arr.len() > MAX_SOURCES {
        return Err(format!("Tối đa {MAX_SOURCES} thư mục nguồn quan trắc."));
    }
    let mut out = Vec::with_capacity(arr.len());
    let mut seen_ids = HashSet::new();

    for (idx, item) in arr.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| format!("Mục thư mục #{} không phải JSON object.", idx + 1))?;

        let raw_path = obj
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("Thư mục #{} thiếu trường path.", idx + 1))?
            .trim()
            .trim_matches('"')
            .trim();
        if raw_path.is_empty() {
            return Err(format!("Đường dẫn thư mục #{} không được để trống.", idx + 1));
        }
        let path = validate_single_line(raw_path, "Đường dẫn thư mục", 1024)?;

        let raw_label = obj
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let fallback_label = Path::new(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&path);
        let label = validate_single_line(
            if raw_label.is_empty() {
                fallback_label
            } else {
                raw_label
            },
            "Tên thư mục nguồn",
            120,
        )?;

        let category_raw = obj
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("raw_record")
            .trim();
        let category = if category_raw.is_empty() {
            "raw_record"
        } else if ALLOWED_CATEGORIES.contains(&category_raw) {
            category_raw
        } else {
            return Err(format!("Loại hồ sơ ISO không hợp lệ: {category_raw}"));
        };

        let scan_mode_raw = obj
            .get("scanMode")
            .and_then(Value::as_str)
            .unwrap_or("recursive")
            .trim();
        let scan_mode = if scan_mode_raw.is_empty() {
            "recursive"
        } else if ALLOWED_SCAN_MODES.contains(&scan_mode_raw) {
            scan_mode_raw
        } else {
            return Err(format!("Chế độ quét không hợp lệ: {scan_mode_raw}"));
        };

        let enabled = match obj.get("enabled") {
            None => true,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("Trường enabled của thư mục #{} phải là true/false.", idx + 1))?,
        };

        let raw_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
        let mut id = if raw_id.is_empty() {
            format!("src-{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
        } else {
            validate_single_line(raw_id, "ID thư mục", 64)?
        };
        if seen_ids.contains(&id) {
            let mut suffix = 2usize;
            while seen_ids.contains(&format!("{id}-{suffix}")) {
                suffix += 1;
            }
            id = format!("{id}-{suffix}");
            if id.len() > 64 {
                id = format!("src-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
            }
        }
        seen_ids.insert(id.clone());

        out.push(SourceFolder {
            id,
            label,
            path,
            category: category.to_string(),
            scan_mode: scan_mode.to_string(),
            enabled,
        });
    }

    Ok(out)
}

pub fn from_raw(raw: &str) -> Result<Vec<SourceFolder>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(defaults());
    }
    let val: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Cấu hình thư mục quan trắc lỗi JSON: {e}"))?;
    validate(&val)
}

pub fn load() -> Vec<SourceFolder> {
    let _g = SOURCE_LOCK.lock();
    let raw = config::read_ini(KEY);
    from_raw(&raw).unwrap_or_else(|_| defaults())
}

pub fn get_sources() -> Value {
    let sources = load();
    json!({ "ok": true, "sources": sources })
}

pub fn save_sources(body: &Value) -> Result<Value, String> {
    let list_val = if body.is_array() {
        body
    } else if let Some(arr) = body.get("sources") {
        arr
    } else {
        return Err("Thiếu danh sách sources.".into());
    };
    let parsed = validate(list_val)?;
    let encoded = serde_json::to_string(&parsed).map_err(|e| e.to_string())?;
    {
        let _g = SOURCE_LOCK.lock();
        config::patch_ini_value(KEY, |_| Ok(encoded.clone()))?;
    }
    app_log::event(
        "INFO",
        "raw_obs_sources_saved",
        json!({"count": parsed.len()}),
    );
    Ok(json!({ "ok": true, "sources": parsed }))
}

fn parse_queries(raw: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in raw.split([',', ';', '\r', '\n']) {
        let q = part.trim();
        if q.is_empty() {
            continue;
        }
        let lower = q.to_lowercase();
        if seen.insert(lower) {
            out.push(q.to_string());
        }
    }
    if out.is_empty() {
        return Err("Vui lòng nhập ít nhất một Sample Code hoặc Sample ID cần tra cứu.".into());
    }
    if out.len() > MAX_QUERIES {
        return Err(format!("Tối đa {MAX_QUERIES} mã mẫu mỗi lượt quét."));
    }
    Ok(out)
}

fn strip_separators(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '-' | '_' | ' ' | '\t'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn matches_with_boundary(candidate: &str, query: &str) -> bool {
    let cand: Vec<char> = candidate.chars().flat_map(|c| c.to_lowercase()).collect();
    let pat: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
    if pat.is_empty() || cand.len() < pat.len() {
        return false;
    }
    let limit = cand.len() - pat.len();
    for start in 0..=limit {
        if cand[start..start + pat.len()] == pat[..] {
            let before_ok = start == 0 || !cand[start - 1].is_alphanumeric();
            let after_idx = start + pat.len();
            let after_ok = after_idx == cand.len() || !cand[after_idx].is_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

fn query_matches_text(candidate: &str, query: &str, filter_mode: &str, flexible_sep: bool) -> bool {
    if query.is_empty() || candidate.is_empty() {
        return false;
    }
    match filter_mode {
        "sample_id" => matches_with_boundary(candidate, query),
        _ => {
            if flexible_sep {
                let c_norm = strip_separators(candidate);
                let q_norm = strip_separators(query);
                !q_norm.is_empty() && c_norm.contains(&q_norm)
            } else {
                candidate.to_lowercase().contains(&query.to_lowercase())
            }
        }
    }
}

fn matching_queries(candidate: &str, queries: &[String], filter_mode: &str, flexible_sep: bool) -> Vec<String> {
    queries
        .iter()
        .filter(|q| query_matches_text(candidate, q, filter_mode, flexible_sep))
        .cloned()
        .collect()
}

fn classify_ext(ext: &str) -> &'static str {
    match ext {
        "pdf" => "pdf",
        "xls" | "xlsx" | "xlsm" | "xlsb" | "csv" => "excel",
        "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff" | "webp" | "gif" => "image",
        "doc" | "docx" | "rtf" => "word",
        "txt" | "log" | "xml" | "json" | "cdf" | "raw" | "d" | "qgd" | "lcd" | "arw" => "data",
        "lnk" => "lnk",
        _ => "other",
    }
}

fn format_ts_ms(ms: i64) -> String {
    if ms <= 0 {
        return "—".to_string();
    }
    DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn is_draft_suspect(name_lower: &str) -> bool {
    let stem = name_lower
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(name_lower);
    let tokens = [
        "nhap", "nháp", "draft", "temp", "bak", "backup", "old", "copy", "(1)", "(2)",
    ];
    tokens.iter().any(|t| stem.contains(t))
}

fn build_file_item(
    source: &SourceFolder,
    full_path: &Path,
    entry: &rustyfiles::Entry,
    rel_path: String,
    match_in: &str,
    matched_queries: Vec<String>,
    token: &Cancellation,
) -> RawObsFileItem {
    let name = entry.name.clone();
    let is_lnk = name.to_ascii_lowercase().ends_with(".lnk");
    let mut resolved_path = String::new();
    let mut resolved_name = name.clone();
    let mut broken_link = false;

    if is_lnk && !token.is_cancelled() {
        let _io = token.io_guard();
        resolved_path = win_fs::resolve_lnk_target(full_path);
        if resolved_path.is_empty() || !win_fs::fast_path_is_file(Path::new(&resolved_path)) {
            broken_link = true;
        }
        if !resolved_path.is_empty() {
            resolved_name = Path::new(&resolved_path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
    }

    let actual_path = if is_lnk && !resolved_path.is_empty() && !broken_link {
        Path::new(&resolved_path)
    } else {
        full_path
    };

    let ext = actual_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext_group = classify_ext(&ext).to_string();

    let (created_ms, readonly, actual_size) = if broken_link {
        (0, false, entry.size)
    } else if let Ok(meta) = fs::metadata(actual_path) {
        let c_ms = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let ro = meta.permissions().readonly();
        let sz = if is_lnk { meta.len() } else { entry.size };
        (c_ms, ro, sz)
    } else {
        (0, false, entry.size)
    };

    let mut qa_flags = Vec::new();
    if broken_link {
        qa_flags.push("broken_link".to_string());
    }
    if actual_size == 0 && !broken_link {
        qa_flags.push("empty_file".to_string());
    }
    if created_ms > 0 && entry.modified_ms > created_ms + 86_400_000 {
        qa_flags.push("modified_after_create".to_string());
    }
    if is_draft_suspect(&name.to_lowercase()) {
        qa_flags.push("draft_suspect".to_string());
    }

    RawObsFileItem {
        source_id: source.id.clone(),
        source_label: source.label.clone(),
        iso_category: source.category.clone(),
        name,
        path: full_path.to_string_lossy().into_owned(),
        rel_path,
        ext,
        ext_group,
        size_bytes: actual_size,
        size_kb: ((actual_size as f64 / 1024.0) * 10.0).round() / 10.0,
        modified_ms: entry.modified_ms,
        modified: format_ts_ms(entry.modified_ms),
        created_ms,
        created: format_ts_ms(created_ms),
        readonly,
        is_lnk,
        resolved_path,
        resolved_name,
        broken_link,
        match_in: match_in.to_string(),
        matched_queries,
        qa_flags,
    }
}

fn scan_source(
    source: &SourceFolder,
    queries: &[String],
    filter_mode: &str,
    flexible_sep: bool,
    include_temp: bool,
    job: &crate::scan_jobs::Job,
    global_matched: &AtomicUsize,
) -> (Vec<RawObsFileItem>, SourceScanSummary) {
    let root = Path::new(&source.path);
    if !root.is_dir() {
        return (
            vec![],
            SourceScanSummary {
                source_id: source.id.clone(),
                label: source.label.clone(),
                path: source.path.clone(),
                category: source.category.clone(),
                scan_mode: source.scan_mode.clone(),
                status: "offline".to_string(),
                error: Some(format!("Không truy cập được thư mục nguồn: {}", source.path)),
                matched_count: 0,
                total_size_kb: 0.0,
                scanned_files: 0,
                scanned_dirs: 0,
                truncated: false,
            },
        );
    }

    let mut raw_hits: Vec<(PathBuf, rustyfiles::Entry, String, String, Vec<String>)> = Vec::new();
    let mut scanned_files = 0usize;
    let mut scanned_dirs = 0usize;
    let mut truncated = false;
    let scan_error: Option<String>;

    match source.scan_mode.as_str() {
        "sample_folder" => {
            let mut top_dirs: Vec<(PathBuf, Vec<String>, Vec<String>)> = Vec::new();
            let cancelled_fn = || job.token.is_cancelled();
            let list_res = rustyfiles::listing::list_dir(root, 128, &cancelled_fn, &mut |batch| {
                for entry in batch {
                    if !include_temp && entry.name.starts_with("~$") {
                        continue;
                    }
                    if entry.is_dir() {
                        scanned_dirs += 1;
                        if entry.attrs & rustyfiles::attrs::REPARSE_POINT == 0 {
                            let direct_mq =
                                matching_queries(&entry.name, queries, filter_mode, flexible_sep);
                            let prefix_mq: Vec<String> = queries
                                .iter()
                                .filter(|q| {
                                    !direct_mq.iter().any(|dm| dm.eq_ignore_ascii_case(q))
                                        && matches_with_boundary(q, &entry.name)
                                })
                                .cloned()
                                .collect();
                            if !direct_mq.is_empty() || !prefix_mq.is_empty() {
                                top_dirs.push((root.join(&entry.name), direct_mq, prefix_mq));
                            }
                        }
                    } else {
                        scanned_files += 1;
                        if scanned_files > MAX_SCANNED_FILES_PER_SOURCE {
                            truncated = true;
                            continue;
                        }
                        let mq = matching_queries(&entry.name, queries, filter_mode, flexible_sep);
                        if !mq.is_empty() {
                            let rel = entry.name.clone();
                            raw_hits.push((root.join(&entry.name), entry, rel, "name".into(), mq));
                        }
                    }
                }
            });
            if let Err(err) = list_res {
                scan_error = Some(format!("{}: {err}", source.path));
            } else {
                let mut sub_err = None;
                for (dir_path, direct_mq, prefix_mq) in top_dirs {
                    if job.token.is_cancelled() || truncated {
                        break;
                    }
                    let res = folder_scan::walk(&dir_path, true, &job.token, &mut |batch| {
                        for (full, entry) in batch {
                            if !include_temp && entry.name.starts_with("~$") {
                                continue;
                            }
                            scanned_files += 1;
                            if scanned_files > MAX_SCANNED_FILES_PER_SOURCE {
                                truncated = true;
                                break;
                            }
                            let rel = full
                                .strip_prefix(root)
                                .unwrap_or(&full)
                                .to_string_lossy()
                                .into_owned();
                            let name_mq =
                                matching_queries(&entry.name, queries, filter_mode, flexible_sep);
                            if !direct_mq.is_empty() {
                                let (match_in, mq) = if !name_mq.is_empty() {
                                    ("name", name_mq)
                                } else {
                                    ("folder", direct_mq.clone())
                                };
                                raw_hits.push((full, entry, rel, match_in.into(), mq));
                            } else if !name_mq.is_empty() {
                                raw_hits.push((full, entry, rel, "name".into(), name_mq));
                            } else {
                                let path_mq = matching_queries(
                                    &rel,
                                    &prefix_mq,
                                    filter_mode,
                                    flexible_sep,
                                );
                                if !path_mq.is_empty() {
                                    raw_hits.push((full, entry, rel, "path".into(), path_mq));
                                }
                            }
                        }
                    });
                    if let Err(e) = res {
                        sub_err = Some(e);
                        break;
                    }
                }
                scan_error = sub_err;
            }
        }
        mode => {
            let recursive = mode != "top_only";
            let res = folder_scan::walk(root, recursive, &job.token, &mut |batch| {
                for (full, entry) in batch {
                    if !include_temp && entry.name.starts_with("~$") {
                        continue;
                    }
                    scanned_files += 1;
                    if scanned_files > MAX_SCANNED_FILES_PER_SOURCE {
                        truncated = true;
                        break;
                    }
                    let rel = full
                        .strip_prefix(root)
                        .unwrap_or(&full)
                        .to_string_lossy()
                        .into_owned();
                    let name_mq = matching_queries(&entry.name, queries, filter_mode, flexible_sep);
                    if !name_mq.is_empty() {
                        raw_hits.push((full, entry, rel, "name".into(), name_mq));
                    } else if recursive {
                        let path_mq = matching_queries(&rel, queries, filter_mode, flexible_sep);
                        if !path_mq.is_empty() {
                            raw_hits.push((full, entry, rel, "path".into(), path_mq));
                        }
                    }
                }
            });
            scan_error = res.err();
        }
    }

    if let Some(err) = scan_error {
        if job.token.is_cancelled() {
            return (
                vec![],
                SourceScanSummary {
                    source_id: source.id.clone(),
                    label: source.label.clone(),
                    path: source.path.clone(),
                    category: source.category.clone(),
                    scan_mode: source.scan_mode.clone(),
                    status: "cancelled".to_string(),
                    error: Some(err),
                    matched_count: 0,
                    total_size_kb: 0.0,
                    scanned_files,
                    scanned_dirs,
                    truncated,
                },
            );
        }
        return (
            vec![],
            SourceScanSummary {
                source_id: source.id.clone(),
                label: source.label.clone(),
                path: source.path.clone(),
                category: source.category.clone(),
                scan_mode: source.scan_mode.clone(),
                status: "offline".to_string(),
                error: Some(err),
                matched_count: 0,
                total_size_kb: 0.0,
                scanned_files,
                scanned_dirs,
                truncated,
            },
        );
    }

    let mut matched_items = Vec::with_capacity(raw_hits.len());
    for chunk in raw_hits.chunks(24) {
        if job.token.is_cancelled() {
            break;
        }
        let mut built_chunk = Vec::with_capacity(chunk.len());
        for (full, entry, rel, match_in, mq) in chunk {
            if job.token.is_cancelled() {
                break;
            }
            built_chunk.push(build_file_item(
                source,
                full,
                entry,
                rel.clone(),
                match_in,
                mq.clone(),
                &job.token,
            ));
        }
        if !built_chunk.is_empty() {
            let total_now = global_matched.fetch_add(built_chunk.len(), Ordering::Relaxed)
                + built_chunk.len();
            job.event(json!({"kind":"append","items":built_chunk}));
            job.progress(json!({
                "completed": total_now,
                "total": total_now,
                "label": format!("Đã tìm thấy {} file quan trắc tại {}…", total_now, source.label)
            }));
            matched_items.extend(built_chunk);
        }
    }

    let total_size_kb = ((matched_items.iter().map(|i| i.size_bytes).sum::<u64>() as f64 / 1024.0)
        * 10.0)
        .round()
        / 10.0;

    (
        matched_items,
        SourceScanSummary {
            source_id: source.id.clone(),
            label: source.label.clone(),
            path: source.path.clone(),
            category: source.category.clone(),
            scan_mode: source.scan_mode.clone(),
            status: "online".to_string(),
            error: None,
            matched_count: global_matched.load(Ordering::Relaxed).min(raw_hits.len()),
            total_size_kb,
            scanned_files,
            scanned_dirs,
            truncated,
        },
    )
}

fn aggregate_and_flag(
    items: &mut [RawObsFileItem],
    mut source_summaries: Vec<SourceScanSummary>,
    queries: &[String],
    elapsed_ms: u128,
) -> Value {
    // Fix matched_count per source summary from actual built items
    let mut per_source_counts: HashMap<String, usize> = HashMap::new();
    for item in items.iter() {
        *per_source_counts.entry(item.source_id.clone()).or_insert(0) += 1;
    }
    for s in &mut source_summaries {
        if s.status == "online" {
            s.matched_count = *per_source_counts.get(&s.source_id).unwrap_or(&0);
        }
    }

    // Flag duplicate_name across different paths
    let mut name_paths: HashMap<String, HashSet<String>> = HashMap::new();
    for item in items.iter() {
        name_paths
            .entry(item.name.to_lowercase())
            .or_default()
            .insert(item.path.to_lowercase());
    }
    for item in items.iter_mut() {
        if name_paths
            .get(&item.name.to_lowercase())
            .is_some_and(|set| set.len() > 1)
            && !item.qa_flags.iter().any(|f| f == "duplicate_name")
        {
            item.qa_flags.push("duplicate_name".to_string());
        }
    }

    items.sort_by_cached_key(|i| (i.source_label.to_lowercase(), i.rel_path.to_lowercase()));

    let total_files = items.len();
    let total_bytes: u64 = items.iter().map(|i| i.size_bytes).sum();
    let total_size_kb = ((total_bytes as f64 / 1024.0) * 10.0).round() / 10.0;

    let sources_total = source_summaries.len();
    let sources_online = source_summaries
        .iter()
        .filter(|s| s.status == "online")
        .count();
    let sources_offline = source_summaries
        .iter()
        .filter(|s| s.status == "offline")
        .count();
    let scanned_files: usize = source_summaries.iter().map(|s| s.scanned_files).sum();
    let scanned_dirs: usize = source_summaries.iter().map(|s| s.scanned_dirs).sum();

    let mut by_cat_map: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let mut by_ext_map: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for item in items.iter() {
        let ce = by_cat_map.entry(item.iso_category.clone()).or_insert((0, 0));
        ce.0 += 1;
        ce.1 += item.size_bytes;

        let ee = by_ext_map.entry(item.ext_group.clone()).or_insert((0, 0));
        ee.0 += 1;
        ee.1 += item.size_bytes;
    }

    let by_category: Vec<Value> = by_cat_map
        .into_iter()
        .map(|(category, (count, bytes))| {
            json!({
                "category": category,
                "count": count,
                "totalSizeKB": ((bytes as f64 / 1024.0) * 10.0).round() / 10.0
            })
        })
        .collect();

    let by_extension: Vec<Value> = by_ext_map
        .into_iter()
        .map(|(ext_group, (count, bytes))| {
            json!({
                "extGroup": ext_group,
                "count": count,
                "totalSizeKB": ((bytes as f64 / 1024.0) * 10.0).round() / 10.0
            })
        })
        .collect();

    let mut missing_queries = 0usize;
    let by_query: Vec<Value> = queries
        .iter()
        .map(|q| {
            let mut q_count = 0usize;
            let mut q_bytes = 0u64;
            let mut cats = HashSet::new();
            let mut q_warn = false;
            for item in items.iter() {
                if item.matched_queries.iter().any(|mq| mq.eq_ignore_ascii_case(q)) {
                    q_count += 1;
                    q_bytes += item.size_bytes;
                    cats.insert(item.iso_category.clone());
                    if !item.qa_flags.is_empty() {
                        q_warn = true;
                    }
                }
            }
            if q_count == 0 {
                missing_queries += 1;
                q_warn = true;
            }
            let mut cat_list: Vec<String> = cats.into_iter().collect();
            cat_list.sort();
            json!({
                "query": q,
                "count": q_count,
                "totalSizeKB": ((q_bytes as f64 / 1024.0) * 10.0).round() / 10.0,
                "categories": cat_list,
                "hasWarning": q_warn
            })
        })
        .collect();

    let mut broken_links = 0usize;
    let mut empty_files = 0usize;
    let mut draft_suspects = 0usize;
    let mut duplicate_names = 0usize;
    let mut modified_after_create = 0usize;
    for item in items.iter() {
        for flag in &item.qa_flags {
            match flag.as_str() {
                "broken_link" => broken_links += 1,
                "empty_file" => empty_files += 1,
                "draft_suspect" => draft_suspects += 1,
                "duplicate_name" => duplicate_names += 1,
                "modified_after_create" => modified_after_create += 1,
                _ => {}
            }
        }
    }

    let checked_at = Local::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    json!({
        "totalFiles": total_files,
        "totalSizeKB": total_size_kb,
        "sourcesTotal": sources_total,
        "sourcesOnline": sources_online,
        "sourcesOffline": sources_offline,
        "scannedFiles": scanned_files,
        "scannedDirs": scanned_dirs,
        "elapsedMs": elapsed_ms,
        "checkedAt": checked_at,
        "bySource": source_summaries,
        "byCategory": by_category,
        "byExtension": by_extension,
        "byQuery": by_query,
        "qaFlags": {
            "brokenLinks": broken_links,
            "emptyFiles": empty_files,
            "draftSuspects": draft_suspects,
            "duplicateNames": duplicate_names,
            "modifiedAfterCreate": modified_after_create,
            "offlineSources": sources_offline,
            "missingQueries": missing_queries
        }
    })
}

fn execute_scan(
    sources: &[SourceFolder],
    queries: &[String],
    filter_mode: &str,
    flexible_sep: bool,
    include_temp: bool,
    job: &crate::scan_jobs::Job,
) -> Result<(Vec<RawObsFileItem>, Value), String> {
    let started = std::time::Instant::now();
    let global_matched = AtomicUsize::new(0);
    let any_cancelled = AtomicBool::new(false);

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(sources.len().clamp(1, 4))
        .build()
        .map_err(|e| e.to_string())?;

    let per_source_results: Vec<(Vec<RawObsFileItem>, SourceScanSummary)> = pool.install(|| {
        sources
            .par_iter()
            .map(|src| {
                if job.token.is_cancelled() {
                    any_cancelled.store(true, Ordering::Relaxed);
                }
                scan_source(
                    src,
                    queries,
                    filter_mode,
                    flexible_sep,
                    include_temp,
                    job,
                    &global_matched,
                )
            })
            .collect()
    });

    job.token.check()?;

    let mut all_items = Vec::new();
    let mut source_summaries = Vec::with_capacity(per_source_results.len());
    for (items, summary) in per_source_results {
        all_items.extend(items);
        source_summaries.push(summary);
    }

    let summary = aggregate_and_flag(
        &mut all_items,
        source_summaries,
        queries,
        started.elapsed().as_millis(),
    );

    let prefetch_paths: Vec<PathBuf> = all_items
        .iter()
        .filter(|i| !i.broken_link)
        .take(8)
        .map(|i| {
            if !i.resolved_path.is_empty() {
                PathBuf::from(&i.resolved_path)
            } else {
                PathBuf::from(&i.path)
            }
        })
        .collect();
    crate::file_cache::prefetch_async(prefetch_paths);

    Ok((all_items, summary))
}

pub fn start(body: Value) -> Value {
    let queries = match parse_queries(body["query"].as_str().unwrap_or("")) {
        Ok(q) => q,
        Err(error) => return json!({"ok":false,"error":error}),
    };
    let filter_mode = match body["filterMode"].as_str().unwrap_or("all") {
        "sample_code" => "sample_code",
        "sample_id" => "sample_id",
        _ => "all",
    };
    let flexible_sep = body["flexibleSeparators"].as_bool().unwrap_or(true);
    let include_temp = body["includeTempFiles"].as_bool().unwrap_or(false);

    let all_sources = load();
    let selected_ids: Option<HashSet<String>> = body["sourceIds"].as_array().map(|arr| {
        arr.iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect()
    });
    let active_sources: Vec<SourceFolder> = all_sources
        .into_iter()
        .filter(|s| {
            s.enabled
                && selected_ids
                    .as_ref()
                    .is_none_or(|ids| ids.is_empty() || ids.contains(&s.id))
        })
        .collect();

    if active_sources.is_empty() {
        return json!({"ok":false,"error":"Chưa có thư mục nguồn quan trắc nào đang bật. Hãy khai báo ít nhất 1 thư mục."});
    }

    let job = match jobs().begin(&body) {
        Ok(job) => job,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    let id = job.id.clone();
    let source_count = active_sources.len();
    let query_count = queries.len();
    app_log::event(
        "INFO",
        "raw_obs_scan_started",
        json!({"jobId": id, "sources": source_count, "queries": query_count, "filterMode": filter_mode}),
    );

    let filter_mode_owned = filter_mode.to_string();
    let queries_ret = queries.clone();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            execute_scan(
                &active_sources,
                &queries,
                &filter_mode_owned,
                flexible_sep,
                include_temp,
                &job,
            )
        }))
        .unwrap_or_else(|_| Err("Không xử lý được lượt quét quan trắc gốc.".into()));

        match &result {
            Ok((items, summary)) => {
                app_log::event(
                    "INFO",
                    "raw_obs_scan_finished",
                    json!({
                        "jobId": job.id,
                        "totalFiles": items.len(),
                        "sourcesOnline": summary["sourcesOnline"],
                        "sourcesOffline": summary["sourcesOffline"],
                        "elapsedMs": summary["elapsedMs"],
                    }),
                );
            }
            Err(error) => {
                app_log::event(
                    if job.token.is_cancelled() {
                        "INFO"
                    } else {
                        "ERROR"
                    },
                    "raw_obs_scan_finished",
                    json!({
                        "jobId": job.id,
                        "cancelled": job.token.is_cancelled(),
                        "error": error
                    }),
                );
            }
        }

        job.finish(match result {
            Ok((items, summary)) => json!({
                "ok": true,
                "items": items,
                "summary": summary
            }),
            Err(error) => json!({
                "ok": false,
                "cancelled": job.token.is_cancelled(),
                "error": error
            }),
        });
    });

    json!({"ok":true,"jobId":id,"sourceCount":source_count,"queries":queries_ret})
}

pub fn status(id: &str, cursor: Option<usize>) -> Value {
    jobs().status(id, cursor)
}

pub fn cancel(body: &Value) -> Value {
    jobs().cancel(body)
}

fn sha256_file(path: &Path) -> Result<(String, u64), String> {
    let actual = if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        let resolved = win_fs::resolve_lnk_target(path);
        if resolved.is_empty() {
            return Err("Shortcut .lnk bị hỏng hoặc không trỏ tới file gốc.".into());
        }
        PathBuf::from(resolved)
    } else {
        path.to_path_buf()
    };

    let meta = fs::metadata(&actual).map_err(|_| "Không tìm thấy hoặc không mở được file.".to_string())?;
    if !meta.is_file() {
        return Err("Đường dẫn không phải là file hợp lệ.".into());
    }
    let size = meta.len();
    if size > MAX_HASH_FILE_BYTES {
        return Err(format!(
            "File vượt giới hạn tính SHA-256 ({} MB > 200 MB).",
            size / (1024 * 1024)
        ));
    }
    let mut file = fs::File::open(&actual).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok((format!("{:x}", hasher.finalize()), size))
}

pub fn hash_files(body: &Value) -> Value {
    let Some(paths_arr) = body["paths"].as_array() else {
        return json!({"ok":false,"error":"Thiếu danh sách paths cần tính SHA-256."});
    };
    let paths: Vec<String> = paths_arr
        .iter()
        .filter_map(|v| v.as_str().map(str::trim))
        .filter(|s| !s.is_empty())
        .take(MAX_HASH_FILES)
        .map(str::to_string)
        .collect();
    if paths.is_empty() {
        return json!({"ok":false,"error":"Chưa chọn file nào để tính SHA-256."});
    }

    let results: Vec<Value> = paths
        .par_iter()
        .map(|p| match sha256_file(Path::new(p)) {
            Ok((hash, size)) => json!({
                "path": p,
                "sha256": hash,
                "sizeBytes": size
            }),
            Err(error) => json!({
                "path": p,
                "sha256": Value::Null,
                "error": error
            }),
        })
        .collect();

    json!({
        "ok": true,
        "hashedAt": Local::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        "results": results
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan_jobs::Job;
    use std::sync::Arc;

    #[test]
    fn sample_id_boundary_matching_and_flexible_separators_work() {
        // Strict token boundary for Sample ID prevents 26-000006-01 matching 26-000006-010
        assert!(query_matches_text(
            "26-000006-01_ICP_MS.pdf",
            "26-000006-01",
            "sample_id",
            false
        ));
        assert!(query_matches_text(
            "Batch\\26-000006-01.xlsx",
            "26-000006-01",
            "sample_id",
            false
        ));
        assert!(!query_matches_text(
            "26-000006-010_ICP_MS.pdf",
            "26-000006-01",
            "sample_id",
            false
        ));

        // Flexible separator mode matches 26-000006 against 26000006_raw.xlsx
        assert!(query_matches_text(
            "26000006_raw.xlsx",
            "26-000006",
            "sample_code",
            true
        ));
        assert!(!query_matches_text(
            "26000006_raw.xlsx",
            "26-000006",
            "sample_code",
            false
        ));
    }

    #[test]
    fn source_validation_rejects_invalid_fields() {
        assert!(validate(&json!([{"label":"Bad","path":""}])).is_err());
        assert!(validate(&json!([{"label":"Bad\nName","path":"C:\\Data"}])).is_err());
        assert!(validate(&json!([{"path":"C:\\Data","category":"unknown_cat"}])).is_err());
        assert!(validate(&json!([{"path":"C:\\Data","scanMode":"bad_mode"}])).is_err());
        assert!(validate(&json!([{"path":"C:\\Data","enabled":"yes"}])).is_err());

        let valid = validate(&json!([
            {"id":"s1","label":"Lab Raw","path":"\"C:\\Data\\Raw\"","category":"instrument","scanMode":"recursive","enabled":true},
            {"id":"s1","path":"C:\\Data\\Calc"}
        ]))
        .unwrap();
        assert_eq!(valid.len(), 2);
        assert_eq!(valid[0].path, r"C:\Data\Raw");
        assert_eq!(valid[1].id, "s1-2");
        assert_eq!(valid[1].label, "Calc");
    }

    #[test]
    fn multi_folder_scan_aggregates_counts_flags_and_handles_offline_source() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("raw-obs-test-{}", uuid::Uuid::new_v4()));
        let dir_raw = root.join("raw_records");
        let dir_inst = root.join("instrument");
        let sample_sub = dir_raw.join("26-000006");
        fs::create_dir_all(&sample_sub).unwrap();
        fs::create_dir_all(&dir_inst).unwrap();

        let f_icp = sample_sub.join("26-000006-01_ICP.pdf");
        let f_empty = sample_sub.join("26-000006-01_empty.txt");
        let f_draft = dir_inst.join("26-000006-01_draft.xlsx");
        let f_dup = dir_inst.join("26-000006-01_ICP.pdf");
        let f_other = dir_inst.join("26-000006-010_other.pdf");

        fs::write(&f_icp, b"%PDF-1.4\nhello").unwrap();
        fs::write(&f_empty, b"").unwrap();
        fs::write(&f_draft, b"PK\x03\x04").unwrap();
        fs::write(&f_dup, b"%PDF-1.4\ndup").unwrap();
        fs::write(&f_other, b"%PDF-1.4\nother").unwrap();

        let sources = vec![
            SourceFolder {
                id: "s-raw".into(),
                label: "Hồ sơ Lab".into(),
                path: dir_raw.to_string_lossy().into_owned(),
                category: "raw_record".into(),
                scan_mode: "sample_folder".into(),
                enabled: true,
            },
            SourceFolder {
                id: "s-inst".into(),
                label: "Dữ liệu máy".into(),
                path: dir_inst.to_string_lossy().into_owned(),
                category: "instrument".into(),
                scan_mode: "recursive".into(),
                enabled: true,
            },
            SourceFolder {
                id: "s-off".into(),
                label: "Ổ mạng offline".into(),
                path: root.join("missing_folder").to_string_lossy().into_owned(),
                category: "calculation".into(),
                scan_mode: "recursive".into(),
                enabled: true,
            },
        ];

        let jobs = Jobs::default();
        let job: Arc<Job> = jobs.begin(&json!({})).unwrap();
        let queries = vec!["26-000006-01".to_string(), "26-999999".to_string()];

        let (items, summary) =
            execute_scan(&sources, &queries, "sample_id", false, false, &job).unwrap();

        // Should match 4 files (f_other 26-000006-010 must be excluded in sample_id mode)
        assert_eq!(items.len(), 4);
        assert!(!items.iter().any(|i| i.name.contains("010_other")));
        assert!(serde_json::to_value(&items[0]).unwrap()["sizeKB"].is_number());
        assert!(summary["bySource"][0]["totalSizeKB"].is_number());

        assert_eq!(summary["totalFiles"], 4);
        assert_eq!(summary["sourcesTotal"], 3);
        assert_eq!(summary["sourcesOnline"], 2);
        assert_eq!(summary["sourcesOffline"], 1);
        assert_eq!(summary["qaFlags"]["emptyFiles"], 1);
        assert_eq!(summary["qaFlags"]["draftSuspects"], 1);
        assert_eq!(summary["qaFlags"]["duplicateNames"], 2);
        assert_eq!(summary["qaFlags"]["offlineSources"], 1);
        assert_eq!(summary["qaFlags"]["missingQueries"], 1);

        let hashed = hash_files(&json!({ "paths": [f_icp.to_string_lossy()] }));
        assert_eq!(hashed["ok"], true);
        let digest = hashed["results"][0]["sha256"].as_str().unwrap();
        assert_eq!(digest.len(), 64);

        let _ = fs::remove_dir_all(&root);
    }
}
