//! Per-feature user rating (1-5 stars) & in-app feedback submission, delivery
//! (local SSD + shared LAN folder + optional Webhook), and Admin aggregation.

use crate::{app_log, config, storage, win_fs};
use chrono::{Local, SecondsFormat};
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

pub const KEY_FOLDER: &str = "FeedbackFolder";
pub const KEY_WEBHOOK: &str = "FeedbackWebhookUrl";

const ALLOWED_FEATURES: &[&str] = &[
    "search", "rawobs", "m1a", "tool", "sign", "merge", "rename", "records", "settings", "general",
];
const ALLOWED_CATEGORIES: &[&str] = &["improvement", "bug", "praise", "support"];

static CFG_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackEntry {
    pub id: String,
    pub created_at: String,
    pub app_version: String,
    pub feature: String,
    pub rating: u8,
    pub category: String,
    pub comment: String,
    pub user_name: String,
    pub department: String,
    pub computer_name: String,
}

pub fn local_feedback_dir() -> PathBuf {
    #[cfg(test)]
    {
        return Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-feedback");
    }
    #[cfg(not(test))]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(config::base_dir)
            .join("Tentamus Lab Assistant")
            .join("feedback")
    }
}

pub fn validate_folder(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim().trim_matches('"').trim();
    if cleaned.contains('\0') || cleaned.contains('\r') || cleaned.contains('\n') {
        return Err("Đường dẫn thư mục góp ý chứa ký tự không hợp lệ.".into());
    }
    if cleaned.len() > 1024 {
        return Err("Đường dẫn thư mục góp ý quá dài (tối đa 1024 ký tự).".into());
    }
    Ok(cleaned.to_string())
}

pub fn validate_webhook(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return Ok(String::new());
    }
    if cleaned.contains('\0')
        || cleaned.contains('\r')
        || cleaned.contains('\n')
        || cleaned.chars().any(char::is_whitespace)
    {
        return Err("Webhook URL không được chứa khoảng trắng hoặc ký tự xuống dòng.".into());
    }
    if cleaned.len() > 1024 {
        return Err("Webhook URL quá dài (tối đa 1024 ký tự).".into());
    }
    if !cleaned.starts_with("https://") && !cleaned.starts_with("http://") {
        return Err("Webhook URL phải bắt đầu bằng https:// hoặc http://.".into());
    }
    Ok(cleaned.to_string())
}

pub fn get_config() -> Value {
    let _g = CFG_LOCK.lock();
    let folder = config::read_ini(KEY_FOLDER);
    let webhook = config::read_ini(KEY_WEBHOOK);
    let online = !folder.is_empty() && win_fs::fast_path_exists(Path::new(&folder));
    json!({
        "ok": true,
        "feedbackFolder": folder,
        "feedbackWebhookUrl": webhook,
        "sharedFolderOnline": online
    })
}

pub fn save_config(body: &Value) -> Result<Value, String> {
    if !body.is_object() {
        return Err("Cấu hình phản hồi phải là đối tượng JSON.".into());
    }
    let mut updates = Vec::new();
    if let Some(v) = body.get("feedbackFolder") {
        let s = v
            .as_str()
            .ok_or_else(|| "feedbackFolder phải là chuỗi.".to_string())?;
        updates.push((KEY_FOLDER.to_string(), validate_folder(s)?));
    }
    if let Some(v) = body.get("feedbackWebhookUrl") {
        let s = v
            .as_str()
            .ok_or_else(|| "feedbackWebhookUrl phải là chuỗi.".to_string())?;
        updates.push((KEY_WEBHOOK.to_string(), validate_webhook(s)?));
    }
    if !updates.is_empty() {
        let _g = CFG_LOCK.lock();
        config::update_ini(&updates)?;
    }
    app_log::event(
        "INFO",
        "feedback_config_saved",
        json!({"hasFolder": !config::read_ini(KEY_FOLDER).is_empty(), "hasWebhook": !config::read_ini(KEY_WEBHOOK).is_empty()}),
    );
    Ok(get_config())
}

pub fn strip_secrets(text: &str) -> String {
    let mut out = text.replace('\0', "");
    let active_key = config::read_ini("GeminiApiKey");
    if active_key.trim().len() >= 4 {
        out = out.replace(active_key.trim(), "[REDACTED_KEY]");
    }
    static AIZA: OnceLock<Regex> = OnceLock::new();
    static OAUTH: OnceLock<Regex> = OnceLock::new();
    out = AIZA
        .get_or_init(|| Regex::new(r"AIza[A-Za-z0-9_-]{12,}").unwrap())
        .replace_all(&out, "[REDACTED_KEY]")
        .into_owned();
    out = OAUTH
        .get_or_init(|| Regex::new(r"AQ\.Ab8RN[A-Za-z0-9_-]*").unwrap())
        .replace_all(&out, "[REDACTED_KEY]")
        .into_owned();
    out
}

fn feature_label(feature: &str) -> &'static str {
    match feature {
        "search" => "Hồ sơ & Kết quả",
        "rawobs" => "Quan trắc gốc (ISO 17025)",
        "m1a" => "M1A ↔ ĐKKN OCR",
        "tool" => "Công cụ File hàng loạt",
        "sign" => "Ký điện tử PDF",
        "merge" => "Nối / Gộp PDF",
        "rename" => "Đổi tên PDF BCKQ",
        "records" => "Đổi tên Excel–PDF",
        "settings" => "Cấu hình & Bộ phận",
        _ => "Tổng quát / Khác",
    }
}

fn category_label(category: &str) -> &'static str {
    match category {
        "bug" => "Báo lỗi",
        "praise" => "Khen ngợi",
        "support" => "Hỗ trợ / Đào tạo",
        _ => "Góp ý cải tiến",
    }
}

fn clean_short(v: &Value, field: &str, max_chars: usize) -> Result<String, String> {
    let raw = match v.get(field) {
        None | Some(Value::Null) => "",
        Some(val) => val
            .as_str()
            .ok_or_else(|| format!("{field} phải là chuỗi văn bản."))?,
    };
    let trimmed = raw.trim();
    if trimmed.contains(['\0', '\r', '\n']) {
        return Err(format!("{field} chứa ký tự xuống dòng không hợp lệ."));
    }
    Ok(strip_secrets(trimmed).chars().take(max_chars).collect())
}

pub fn build_entry(body: &Value) -> Result<FeedbackEntry, String> {
    if !body.is_object() {
        return Err("Dữ liệu đánh giá phải là JSON object.".into());
    }
    let feature = body["feature"]
        .as_str()
        .unwrap_or("general")
        .trim()
        .to_ascii_lowercase();
    if !ALLOWED_FEATURES.contains(&feature.as_str()) {
        return Err(format!("Mã chức năng không hợp lệ: {feature}"));
    }

    let rating_u64 = body["rating"]
        .as_u64()
        .ok_or_else(|| "Vui lòng chọn số sao đánh giá từ 1 đến 5.".to_string())?;
    if !(1..=5).contains(&rating_u64) {
        return Err("Điểm đánh giá phải nằm trong khoảng 1–5 sao.".into());
    }

    let category = body["category"]
        .as_str()
        .unwrap_or("improvement")
        .trim()
        .to_ascii_lowercase();
    if !ALLOWED_CATEGORIES.contains(&category.as_str()) {
        return Err(format!("Loại góp ý không hợp lệ: {category}"));
    }

    let raw_comment = match body.get("comment") {
        None | Some(Value::Null) => "",
        Some(v) => v
            .as_str()
            .ok_or_else(|| "Nội dung góp ý phải là văn bản.".to_string())?,
    };
    let comment: String = strip_secrets(raw_comment.trim()).chars().take(2000).collect();

    if rating_u64 <= 3 && comment.is_empty() {
        return Err("Khi đánh giá từ 3 sao trở xuống, vui lòng ghi ngắn gọn lý do để đội ngũ cải thiện.".into());
    }

    let user_name = clean_short(body, "userName", 100)?;
    let department = clean_short(body, "department", 60)?;
    let include_ctx = body["includeContext"].as_bool().unwrap_or(true);
    let computer_name = if include_ctx {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    } else {
        String::new()
    };

    Ok(FeedbackEntry {
        id: uuid::Uuid::new_v4().to_string(),
        created_at: Local::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        app_version: config::APP_VERSION.to_string(),
        feature,
        rating: rating_u64 as u8,
        category,
        comment,
        user_name,
        department,
        computer_name,
    })
}

fn sanitize_filename_token(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let t = cleaned.trim_matches('_');
    if t.is_empty() {
        "pc".to_string()
    } else {
        t.chars().take(32).collect()
    }
}

fn post_webhook(url: &str, entry: &FeedbackEntry) -> Result<(), String> {
    let stars = "★".repeat(entry.rating as usize) + &"☆".repeat(5 - entry.rating as usize);
    let who = match (entry.user_name.is_empty(), entry.department.is_empty()) {
        (true, true) => "Ẩn danh".to_string(),
        (false, true) => entry.user_name.clone(),
        (true, false) => entry.department.clone(),
        (false, false) => format!("{} ({})", entry.user_name, entry.department),
    };
    let summary_text = format!(
        "[Tentamus Lab Assistant v{}] {} ({}/5)\nChức năng: {} · Loại: {}\nNgười gửi: {} · Máy: {}\nNội dung: {}",
        entry.app_version,
        stars,
        entry.rating,
        feature_label(&entry.feature),
        category_label(&entry.category),
        who,
        if entry.computer_name.is_empty() { "—" } else { &entry.computer_name },
        if entry.comment.is_empty() { "(Không có ghi chú)" } else { &entry.comment }
    );
    let payload = json!({
        "text": summary_text,
        "feedback": entry
    });
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();
    agent
        .post(url)
        .set("Content-Type", "application/json; charset=utf-8")
        .send_json(payload)
        .map(|_| ())
        .map_err(|e| format!("Webhook chưa phản hồi: {e}"))
}

fn submit_with_targets(
    body: &Value,
    local_dir: &Path,
    shared_folder: Option<&str>,
    webhook_url: Option<&str>,
) -> Result<Value, String> {
    let entry = build_entry(body)?;
    fs::create_dir_all(local_dir).map_err(|e| format!("Không tạo được thư mục feedback cục bộ: {e}"))?;
    let bytes = serde_json::to_vec_pretty(&entry).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let short_id: String = entry.id.chars().take(8).collect();
    let local_file = local_dir.join(format!("{stamp}_{}_{short_id}.json", entry.feature));
    storage::atomic_write(&local_file, &bytes)?;

    let mut warnings = Vec::new();
    let mut delivered_folder = false;
    if let Some(folder) = shared_folder.map(str::trim).filter(|s| !s.is_empty()) {
        let dir_path = Path::new(folder);
        let anchor_ok = win_fs::fast_path_exists(dir_path)
            || dir_path.parent().is_some_and(win_fs::fast_path_exists);
        if anchor_ok {
            if let Err(e) = fs::create_dir_all(dir_path) {
                warnings.push(format!("Không mở được thư mục góp ý chung: {e}"));
            } else {
                let pc_tok = sanitize_filename_token(&entry.computer_name);
                let dst = dir_path.join(format!("{stamp}_{pc_tok}_{}_{short_id}.json", entry.feature));
                match storage::atomic_write(&dst, &bytes) {
                    Ok(()) => delivered_folder = true,
                    Err(e) => warnings.push(format!("Chưa ghi được vào thư mục góp ý chung: {e}")),
                }
            }
        } else {
            warnings.push(format!("Thư mục góp ý chung hiện không truy cập được: {folder}"));
        }
    }

    let mut delivered_webhook = false;
    if let Some(url) = webhook_url.map(str::trim).filter(|s| !s.is_empty()) {
        match post_webhook(url, &entry) {
            Ok(()) => delivered_webhook = true,
            Err(e) => warnings.push(e),
        }
    }

    app_log::event(
        "INFO",
        "feedback_submitted",
        json!({
            "feature": entry.feature,
            "rating": entry.rating,
            "category": entry.category,
            "deliveredFolder": delivered_folder,
            "deliveredWebhook": delivered_webhook,
            "warnings": warnings.len()
        }),
    );

    Ok(json!({
        "ok": true,
        "entry": entry,
        "deliveredLocal": true,
        "deliveredFolder": delivered_folder,
        "deliveredWebhook": delivered_webhook,
        "warnings": warnings
    }))
}

pub fn submit(body: &Value) -> Result<Value, String> {
    let folder = config::read_ini(KEY_FOLDER);
    let webhook = config::read_ini(KEY_WEBHOOK);
    submit_with_targets(
        body,
        &local_feedback_dir(),
        Some(&folder),
        Some(&webhook),
    )
}

fn read_dir_entries(dir: &Path, map: &mut HashMap<String, FeedbackEntry>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            if let Ok(bytes) = fs::read(&p) {
                if let Ok(entry) = serde_json::from_slice::<FeedbackEntry>(&bytes) {
                    map.entry(entry.id.clone()).or_insert(entry);
                }
            }
        }
    }
}

fn summary_from_dirs(
    local_dir: &Path,
    shared_folder: &str,
    has_webhook: bool,
    limit: usize,
) -> Value {
    let mut map: HashMap<String, FeedbackEntry> = HashMap::new();
    read_dir_entries(local_dir, &mut map);

    let shared_online = !shared_folder.is_empty() && win_fs::fast_path_exists(Path::new(shared_folder));
    if shared_online {
        read_dir_entries(Path::new(shared_folder), &mut map);
    }

    let mut all: Vec<FeedbackEntry> = map.into_values().collect();
    all.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    let total_count = all.len();
    let sum_rating: u64 = all.iter().map(|e| e.rating as u64).sum();
    let avg_rating = if total_count == 0 {
        0.0
    } else {
        ((sum_rating as f64 / total_count as f64) * 100.0).round() / 100.0
    };

    let mut rating_counts = [0usize; 6];
    let mut feat_map: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let mut cat_map: BTreeMap<String, usize> = BTreeMap::new();
    let mut dept_map: BTreeMap<String, usize> = BTreeMap::new();

    for e in &all {
        if (1..=5).contains(&e.rating) {
            rating_counts[e.rating as usize] += 1;
        }
        let fe = feat_map.entry(e.feature.clone()).or_insert((0, 0));
        fe.0 += 1;
        fe.1 += e.rating as u64;
        *cat_map.entry(e.category.clone()).or_insert(0) += 1;
        if !e.department.is_empty() {
            *dept_map.entry(e.department.clone()).or_insert(0) += 1;
        }
    }

    let by_feature: Vec<Value> = feat_map
        .into_iter()
        .map(|(feature, (count, sum))| {
            let avg = ((sum as f64 / count as f64) * 100.0).round() / 100.0;
            json!({
                "feature": feature,
                "label": feature_label(&feature),
                "count": count,
                "avgRating": avg
            })
        })
        .collect();

    let by_category: Vec<Value> = cat_map
        .into_iter()
        .map(|(category, count)| json!({"category": category, "label": category_label(&category), "count": count}))
        .collect();

    let by_department: Vec<Value> = dept_map
        .into_iter()
        .map(|(department, count)| json!({"department": department, "count": count}))
        .collect();

    let capped: Vec<FeedbackEntry> = all.into_iter().take(limit.clamp(1, 500)).collect();

    json!({
        "ok": true,
        "totalCount": total_count,
        "avgRating": avg_rating,
        "ratingCounts": {
            "1": rating_counts[1],
            "2": rating_counts[2],
            "3": rating_counts[3],
            "4": rating_counts[4],
            "5": rating_counts[5]
        },
        "byFeature": by_feature,
        "byCategory": by_category,
        "byDepartment": by_department,
        "sharedFolder": shared_folder,
        "sharedFolderOnline": shared_online,
        "hasWebhook": has_webhook,
        "items": capped
    })
}

pub fn summary(limit: usize) -> Value {
    let folder = config::read_ini(KEY_FOLDER);
    let webhook = config::read_ini(KEY_WEBHOOK);
    summary_from_dirs(&local_feedback_dir(), &folder, !webhook.trim().is_empty(), limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_validation_rejects_bad_rating_feature_and_strips_api_key() {
        assert!(build_entry(&json!({"feature":"unknown","rating":5})).is_err());
        assert!(build_entry(&json!({"feature":"rawobs","rating":0})).is_err());
        assert!(build_entry(&json!({"feature":"rawobs","rating":6})).is_err());
        assert!(build_entry(&json!({"feature":"rawobs","rating":3,"comment":""})).is_err());
        assert!(validate_webhook("ftp://bad.example").is_err());
        assert!(validate_webhook("https://ok.example/hook").is_ok());

        let fake_key = concat!("AIza", "SySecretToken1234567890");
        let ok = build_entry(&json!({
            "feature": "rawobs",
            "rating": 5,
            "category": "improvement",
            "userName": "VietNQ",
            "department": "QA",
            "comment": format!("Rất nhanh tại Z:\\Sample Code 2026! Đừng lộ key {fake_key}")
        }))
        .unwrap();
        assert!(ok.comment.contains(r"Z:\Sample Code 2026"));
        assert!(!ok.comment.contains("SecretToken"));
        assert!(!ok.comment.contains(fake_key));
        assert!(ok.comment.contains("[REDACTED_KEY]"));
    }

    #[test]
    fn feedback_local_shared_dedup_and_summary_aggregation_work() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("feedback-test-{}", uuid::Uuid::new_v4()));
        let local = root.join("local");
        let shared = root.join("shared");
        fs::create_dir_all(&shared).unwrap();

        let r1 = submit_with_targets(
            &json!({
                "feature": "rawobs",
                "rating": 5,
                "category": "praise",
                "userName": "QA User",
                "department": "QA",
                "comment": "Tuyệt vời"
            }),
            &local,
            Some(&shared.to_string_lossy()),
            None,
        )
        .unwrap();
        assert_eq!(r1["deliveredLocal"], true);
        assert_eq!(r1["deliveredFolder"], true);

        let r2 = submit_with_targets(
            &json!({
                "feature": "sign",
                "rating": 3,
                "category": "bug",
                "userName": "CS User",
                "department": "CS",
                "comment": "Cần thêm trang ký mặc định"
            }),
            &local,
            Some(&shared.to_string_lossy()),
            None,
        )
        .unwrap();
        assert_eq!(r2["deliveredLocal"], true);

        // Add another user's entry directly into shared folder
        let other = FeedbackEntry {
            id: uuid::Uuid::new_v4().to_string(),
            created_at: "2026-12-06T12:00:00+07:00".into(),
            app_version: config::APP_VERSION.into(),
            feature: "rawobs".into(),
            rating: 4,
            category: "improvement".into(),
            comment: "Từ máy khác gửi lên".into(),
            user_name: "Lab User".into(),
            department: "Lab".into(),
            computer_name: "LAB-PC-02".into(),
        };
        fs::write(
            shared.join("remote_entry.json"),
            serde_json::to_vec(&other).unwrap(),
        )
        .unwrap();

        let sum = summary_from_dirs(&local, &shared.to_string_lossy(), false, 100);
        assert_eq!(sum["totalCount"], 3); // 2 shared+local deduplicated + 1 remote = 3
        assert_eq!(sum["avgRating"], 4.0);
        assert_eq!(sum["sharedFolderOnline"], true);
        assert_eq!(sum["ratingCounts"]["5"], 1);
        assert_eq!(sum["ratingCounts"]["4"], 1);
        assert_eq!(sum["ratingCounts"]["3"], 1);

        let _ = fs::remove_dir_all(&root);
    }
}
