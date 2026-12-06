//! Per-feature user rating (1-5 stars) & in-app feedback submission, delivery
//! (local SSD + shared LAN folder + optional Webhook + direct GitHub by PC/IP),
//! and Admin aggregation.

use crate::{app_log, config, storage, win_fs};
use base64::Engine as _;
use chrono::{Local, SecondsFormat};
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    net::{IpAddr, UdpSocket},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

pub const KEY_FOLDER: &str = "FeedbackFolder";
pub const KEY_WEBHOOK: &str = "FeedbackWebhookUrl";
pub const KEY_GH_REPO: &str = "FeedbackGitHubRepo";
pub const KEY_GH_TOKEN: &str = "FeedbackGitHubToken";
pub const KEY_GH_GROUP_BY: &str = "FeedbackGitHubGroupBy";
pub const KEY_GH_MODE: &str = "FeedbackGitHubMode";

const ALLOWED_FEATURES: &[&str] = &[
    "search", "rawobs", "m1a", "tool", "sign", "merge", "rename", "records", "settings", "general",
];
const ALLOWED_CATEGORIES: &[&str] = &["improvement", "bug", "praise", "support"];

static CFG_LOCK: Mutex<()> = Mutex::new(());
static SYNC_LOCK: Mutex<()> = Mutex::new(());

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
    #[serde(default)]
    pub local_ip: String,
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

pub fn validate_github_repo(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return Ok(String::new());
    }
    if cleaned.len() > 200 || cleaned.contains(['\0', '\r', '\n']) {
        return Err("Tên repo GitHub quá dài hoặc chứa ký tự không hợp lệ.".into());
    }
    let parts: Vec<&str> = cleaned.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|p| {
            p.is_empty()
                || !p
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
    {
        return Err("Repo GitHub nhận feedback phải có dạng owner/repo (vd: VietNQ1985/tentamus-feedback).".into());
    }
    Ok(cleaned.to_string())
}

pub fn validate_github_token(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim();
    if cleaned.contains('\0')
        || cleaned.contains('\r')
        || cleaned.contains('\n')
        || cleaned.chars().any(char::is_whitespace)
    {
        return Err("GitHub Token không được chứa khoảng trắng hoặc ký tự xuống dòng.".into());
    }
    if cleaned.len() > 512 {
        return Err("GitHub Token quá dài (tối đa 512 ký tự).".into());
    }
    Ok(cleaned.to_string())
}

pub fn validate_github_group_by(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim().to_ascii_lowercase();
    match cleaned.as_str() {
        "" | "machine" => Ok("machine".to_string()),
        "ip" => Ok("ip".to_string()),
        "machine_ip" => Ok("machine_ip".to_string()),
        _ => Err("Kiểu gom nhóm GitHub phải là machine, ip hoặc machine_ip.".into()),
    }
}

pub fn validate_github_mode(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim().to_ascii_lowercase();
    match cleaned.as_str() {
        "" | "issue" => Ok("issue".to_string()),
        "file" => Ok("file".to_string()),
        _ => Err("Chế độ lưu GitHub phải là issue hoặc file.".into()),
    }
}

pub fn mask_token(tok: &str) -> String {
    let trimmed = tok.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return String::new();
    }
    if count <= 8 {
        return "••••".to_string();
    }
    let head: String = trimmed.chars().take(4).collect();
    let tail: String = trimmed.chars().skip(count - 4).collect();
    format!("{head}••••{tail}")
}

/// Inspects the local routing table via unconnected UDP sockets (sends zero packets)
/// to resolve the active LAN IPv4 address for machine identification.
pub fn detect_local_ipv4() -> String {
    const TARGETS: &[&str] = &[
        "192.0.2.1:80",
        "10.255.255.255:1",
        "192.168.1.1:80",
        "172.16.0.1:80",
        "8.8.8.8:80",
    ];
    for target in TARGETS {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let IpAddr::V4(v4) = addr.ip() {
                        if !v4.is_loopback() && !v4.is_unspecified() {
                            return v4.to_string();
                        }
                    }
                }
            }
        }
    }
    String::new()
}

pub fn get_config() -> Value {
    let _g = CFG_LOCK.lock();
    let folder = config::read_ini(KEY_FOLDER);
    let webhook = config::read_ini(KEY_WEBHOOK);
    let gh_repo = config::read_ini(KEY_GH_REPO);
    let gh_token = config::read_ini(KEY_GH_TOKEN);
    let gh_group_by = validate_github_group_by(&config::read_ini(KEY_GH_GROUP_BY))
        .unwrap_or_else(|_| "machine".to_string());
    let gh_mode = validate_github_mode(&config::read_ini(KEY_GH_MODE))
        .unwrap_or_else(|_| "issue".to_string());
    let online = !folder.is_empty() && win_fs::fast_path_exists(Path::new(&folder));
    let machine_name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let local_ip = detect_local_ipv4();
    json!({
        "ok": true,
        "feedbackFolder": folder,
        "feedbackWebhookUrl": webhook,
        "sharedFolderOnline": online,
        "feedbackGithubRepo": gh_repo,
        "hasGithubToken": !gh_token.trim().is_empty(),
        "githubTokenMasked": mask_token(&gh_token),
        "feedbackGithubGroupBy": gh_group_by,
        "feedbackGithubMode": gh_mode,
        "machineName": machine_name,
        "localIp": local_ip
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
    if let Some(v) = body.get("feedbackGithubRepo") {
        let s = v
            .as_str()
            .ok_or_else(|| "feedbackGithubRepo phải là chuỗi.".to_string())?;
        updates.push((KEY_GH_REPO.to_string(), validate_github_repo(s)?));
    }
    if body.get("clearGithubToken").and_then(|v| v.as_bool()) == Some(true) {
        updates.push((KEY_GH_TOKEN.to_string(), String::new()));
    } else if let Some(v) = body.get("feedbackGithubToken") {
        let s = v
            .as_str()
            .ok_or_else(|| "feedbackGithubToken phải là chuỗi.".to_string())?;
        let cleaned = validate_github_token(s)?;
        if !cleaned.is_empty() {
            app_log::register_secret(&cleaned);
            updates.push((KEY_GH_TOKEN.to_string(), cleaned));
        }
    }
    if let Some(v) = body.get("feedbackGithubGroupBy") {
        let s = v
            .as_str()
            .ok_or_else(|| "feedbackGithubGroupBy phải là chuỗi.".to_string())?;
        updates.push((KEY_GH_GROUP_BY.to_string(), validate_github_group_by(s)?));
    }
    if let Some(v) = body.get("feedbackGithubMode") {
        let s = v
            .as_str()
            .ok_or_else(|| "feedbackGithubMode phải là chuỗi.".to_string())?;
        updates.push((KEY_GH_MODE.to_string(), validate_github_mode(s)?));
    }
    if !updates.is_empty() {
        let _g = CFG_LOCK.lock();
        config::update_ini(&updates)?;
    }
    app_log::event(
        "INFO",
        "feedback_config_saved",
        json!({
            "hasFolder": !config::read_ini(KEY_FOLDER).is_empty(),
            "hasWebhook": !config::read_ini(KEY_WEBHOOK).is_empty(),
            "hasGithubRepo": !config::read_ini(KEY_GH_REPO).is_empty(),
            "hasGithubToken": !config::read_ini(KEY_GH_TOKEN).is_empty(),
        }),
    );
    Ok(get_config())
}

pub fn strip_secrets(text: &str) -> String {
    let mut out = text.replace('\0', "");
    for ini_key in ["GeminiApiKey", KEY_GH_TOKEN] {
        let active_key = config::read_ini(ini_key);
        if active_key.trim().len() >= 4 {
            out = out.replace(active_key.trim(), "[REDACTED_KEY]");
        }
    }
    static AIZA: OnceLock<Regex> = OnceLock::new();
    static OAUTH: OnceLock<Regex> = OnceLock::new();
    static GH_PAT: OnceLock<Regex> = OnceLock::new();
    out = AIZA
        .get_or_init(|| Regex::new(r"AIza[A-Za-z0-9_-]{12,}").unwrap())
        .replace_all(&out, "[REDACTED_KEY]")
        .into_owned();
    out = OAUTH
        .get_or_init(|| Regex::new(r"AQ\.Ab8RN[A-Za-z0-9_-]*").unwrap())
        .replace_all(&out, "[REDACTED_KEY]")
        .into_owned();
    out = GH_PAT
        .get_or_init(|| Regex::new(r"(?:gh[pous]|github_pat)_[A-Za-z0-9_]{20,}").unwrap())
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
    let local_ip = if include_ctx {
        detect_local_ipv4()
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
        local_ip,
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

fn sanitize_group_token(raw: &str, max_len: usize) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    cleaned
        .trim_matches(|c| c == '_' || c == '.')
        .chars()
        .take(max_len)
        .collect()
}

pub fn machine_group_key(entry: &FeedbackEntry, group_by: &str) -> String {
    let pc = sanitize_group_token(&entry.computer_name, 32);
    let ip = sanitize_group_token(&entry.local_ip, 32);
    match group_by.trim().to_ascii_lowercase().as_str() {
        "ip" => {
            if !ip.is_empty() {
                format!("IP-{ip}")
            } else if !pc.is_empty() {
                format!("PC-{pc}")
            } else {
                "UNKNOWN".to_string()
            }
        }
        "machine_ip" => match (!pc.is_empty(), !ip.is_empty()) {
            (true, true) => format!("PC-{pc}_IP-{ip}"),
            (true, false) => format!("PC-{pc}"),
            (false, true) => format!("IP-{ip}"),
            (false, false) => "UNKNOWN".to_string(),
        },
        _ => {
            if !pc.is_empty() {
                format!("PC-{pc}")
            } else if !ip.is_empty() {
                format!("IP-{ip}")
            } else {
                "UNKNOWN".to_string()
            }
        }
    }
}

pub fn format_feedback_markdown(entry: &FeedbackEntry, group_key: &str) -> String {
    let stars = "★".repeat(entry.rating as usize) + &"☆".repeat(5 - entry.rating as usize);
    let who = match (entry.user_name.is_empty(), entry.department.is_empty()) {
        (true, true) => "Ẩn danh".to_string(),
        (false, true) => entry.user_name.clone(),
        (true, false) => entry.department.clone(),
        (false, false) => format!("{} ({})", entry.user_name, entry.department),
    };
    let pc = if entry.computer_name.is_empty() { "—" } else { &entry.computer_name };
    let ip = if entry.local_ip.is_empty() { "—" } else { &entry.local_ip };
    let body_comment = if entry.comment.trim().is_empty() {
        "_(Không có ghi chú)_"
    } else {
        entry.comment.trim()
    };
    format!(
        "### {stars} ({rating}/5) — {feat}\n\
        - **Nhóm máy:** `{group_key}` | **Tên máy:** `{pc}` | **IP LAN:** `{ip}`\n\
        - **Loại phản hồi:** {cat} | **Người gửi:** {who}\n\
        - **Phiên bản:** v{ver} | **Thời gian:** `{ts}` | **ID:** `{id}`\n\n\
        **Nội dung góp ý:**\n\n{body_comment}\n",
        rating = entry.rating,
        feat = feature_label(&entry.feature),
        cat = category_label(&entry.category),
        ver = entry.app_version,
        ts = entry.created_at,
        id = entry.id,
    )
}

fn github_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .build()
}

fn github_req(req: ureq::Request, token: &str) -> ureq::Request {
    req.set("Authorization", &format!("Bearer {}", token.trim()))
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .set("User-Agent", &format!("Tentamus-Lab-Assistant/{}", config::APP_VERSION))
}

fn map_github_err(action: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(401, _) => {
            format!("GitHub từ chối xác thực khi {action} (401): Token không hợp lệ hoặc đã hết hạn.")
        }
        ureq::Error::Status(403, _) => {
            format!("GitHub không đủ quyền khi {action} (403): Kiểm tra quyền Issues / Contents của Token hoặc rate-limit.")
        }
        ureq::Error::Status(404, _) => {
            format!("Không tìm thấy repo hoặc chưa bật Issues/quyền truy cập khi {action} (404).")
        }
        ureq::Error::Status(422, resp) => {
            let detail = resp.into_string().unwrap_or_default();
            let clean = strip_secrets(&detail);
            format!("GitHub báo dữ liệu không hợp lệ khi {action} (422): {}", clean.chars().take(240).collect::<String>())
        }
        ureq::Error::Status(code, _) => {
            format!("GitHub trả về mã lỗi HTTP {code} khi {action}.")
        }
        ureq::Error::Transport(t) => {
            format!("Lỗi kết nối mạng tới GitHub khi {action}: {}", t.kind())
        }
    }
}

fn entry_stamp_token(created_at: &str) -> String {
    let digits: String = created_at.chars().filter(|c| c.is_ascii_digit()).take(14).collect();
    if digits.len() >= 14 {
        format!("{}_{}", &digits[..8], &digits[8..14])
    } else {
        Local::now().format("%Y%m%d_%H%M%S").to_string()
    }
}

fn deliver_to_github(
    repo: &str,
    token: &str,
    group_by: &str,
    mode: &str,
    entry: &FeedbackEntry,
) -> Result<String, String> {
    let repo = validate_github_repo(repo)?;
    let token = validate_github_token(token)?;
    if repo.is_empty() || token.is_empty() {
        return Err("Chưa cấu hình đầy đủ Repo và Token GitHub nhận feedback.".into());
    }
    let group_key = machine_group_key(entry, group_by);
    let agent = github_agent();
    let base = format!("https://api.github.com/repos/{repo}");

    if mode == "file" {
        let stamp = entry_stamp_token(&entry.created_at);
        let short_id: String = entry.id.chars().take(8).collect();
        let file_path = format!("feedback/{group_key}/{stamp}_{}_{short_id}.json", entry.feature);
        let bytes = serde_json::to_vec_pretty(entry).map_err(|e| e.to_string())?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        let put_url = format!("{base}/contents/{file_path}");
        let body = json!({
            "message": format!("feedback({group_key}): {}★ [{}]", entry.rating, entry.feature),
            "content": b64
        });
        let resp = github_req(agent.put(&put_url), &token)
            .send_json(body)
            .map_err(|e| map_github_err("lưu file JSON lên GitHub", e))?;
        let val: Value = resp.into_json().unwrap_or_else(|_| json!({}));
        let html_url = val["content"]["html_url"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("https://github.com/{repo}/blob/main/{file_path}"));
        return Ok(html_url);
    }

    // Default: "issue" — 1 Issue per machine/IP group, append feedback as comments.
    let prefix = format!("[Feedback][{group_key}]");
    let prefix_lower = prefix.to_ascii_lowercase();
    let list_url = format!("{base}/issues?state=open&per_page=100");
    let list_resp = github_req(agent.get(&list_url), &token)
        .call()
        .map_err(|e| map_github_err("tìm Issue theo máy trên GitHub", e))?;
    let issues: Vec<Value> = list_resp
        .into_json()
        .map_err(|e| format!("Phản hồi danh sách Issue GitHub không hợp lệ: {e}"))?;

    let matched = issues.iter().find(|item| {
        item.get("pull_request").is_none()
            && item["title"]
                .as_str()
                .is_some_and(|t| t.trim().to_ascii_lowercase().starts_with(&prefix_lower))
    });

    let md = format_feedback_markdown(entry, &group_key);
    if let Some(issue) = matched {
        let number = issue["number"]
            .as_u64()
            .ok_or_else(|| "Thiếu số Issue trên GitHub.".to_string())?;
        let comment_url = format!("{base}/issues/{number}/comments");
        let resp = github_req(agent.post(&comment_url), &token)
            .send_json(json!({"body": md}))
            .map_err(|e| map_github_err("gửi bình luận vào Issue máy trạm", e))?;
        let val: Value = resp.into_json().unwrap_or_else(|_| json!({}));
        let html_url = val["html_url"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| issue["html_url"].as_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("https://github.com/{repo}/issues/{number}"));
        return Ok(html_url);
    }

    let pc_part = if entry.computer_name.is_empty() {
        String::new()
    } else {
        format!(" {}", entry.computer_name)
    };
    let ip_part = if entry.local_ip.is_empty() {
        String::new()
    } else {
        format!(" ({})", entry.local_ip)
    };
    let title = format!("{prefix}{pc_part}{ip_part}");
    let issue_body = format!(
        "## Tổng hợp Feedback tự động theo máy trạm\n\
        - **Khóa gom nhóm:** `{group_key}`\n\
        - **Tên máy:** `{pc}`\n\
        - **IP LAN:** `{ip}`\n\n---\n\n{md}",
        pc = if entry.computer_name.is_empty() { "—" } else { &entry.computer_name },
        ip = if entry.local_ip.is_empty() { "—" } else { &entry.local_ip },
    );

    let create_url = format!("{base}/issues");
    let with_labels = json!({
        "title": title,
        "body": issue_body,
        "labels": ["feedback"]
    });
    let resp = match github_req(agent.post(&create_url), &token).send_json(with_labels) {
        Ok(r) => r,
        Err(ureq::Error::Status(422, _)) => github_req(agent.post(&create_url), &token)
            .send_json(json!({
                "title": title,
                "body": issue_body
            }))
            .map_err(|e| map_github_err("tạo Issue mới cho máy trạm", e))?,
        Err(e) => return Err(map_github_err("tạo Issue mới cho máy trạm", e)),
    };
    let val: Value = resp.into_json().unwrap_or_else(|_| json!({}));
    let html_url = val["html_url"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("https://github.com/{repo}/issues"));
    Ok(html_url)
}

fn synced_manifest_path(local_dir: &Path) -> PathBuf {
    local_dir.join(".github_synced.json")
}

fn load_synced_vec(local_dir: &Path) -> Vec<String> {
    let p = synced_manifest_path(local_dir);
    let Ok(bytes) = fs::read(&p) else {
        return Vec::new();
    };
    serde_json::from_slice::<Vec<String>>(&bytes).unwrap_or_default()
}

fn record_synced_id(local_dir: &Path, id: &str) {
    if id.trim().is_empty() {
        return;
    }
    let _g = SYNC_LOCK.lock();
    let mut ids = load_synced_vec(local_dir);
    if ids.iter().any(|x| x == id) {
        return;
    }
    ids.push(id.to_string());
    if ids.len() > 5000 {
        let drop_n = ids.len() - 5000;
        ids.drain(0..drop_n);
    }
    let _ = fs::create_dir_all(local_dir);
    if let Ok(bytes) = serde_json::to_vec(&ids) {
        let _ = storage::atomic_write(&synced_manifest_path(local_dir), &bytes);
    }
}

pub fn test_github_connection(body: &Value) -> Result<Value, String> {
    let req_repo = body
        .get("feedbackGithubRepo")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let req_token = body
        .get("feedbackGithubToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let raw_repo = if req_repo.is_empty() {
        config::read_ini(KEY_GH_REPO)
    } else {
        req_repo.to_string()
    };
    let raw_token = if req_token.is_empty() {
        config::read_ini(KEY_GH_TOKEN)
    } else {
        req_token.to_string()
    };
    let repo = validate_github_repo(&raw_repo)?;
    let token = validate_github_token(&raw_token)?;
    if repo.is_empty() {
        return Err("Vui lòng nhập tên repo GitHub nhận feedback (dạng owner/repo).".into());
    }
    if token.is_empty() {
        return Err("Vui lòng nhập hoặc lưu GitHub Personal Access Token trước khi kiểm tra.".into());
    }
    app_log::register_secret(&token);

    let agent = github_agent();
    let url = format!("https://api.github.com/repos/{repo}");
    let resp = github_req(agent.get(&url), &token)
        .call()
        .map_err(|e| map_github_err("kiểm tra kết nối repo GitHub", e))?;
    let info: Value = resp
        .into_json()
        .map_err(|e| format!("Không đọc được thông tin repo từ GitHub: {e}"))?;
    let is_private = info["private"].as_bool().unwrap_or(false);
    let has_issues = info["has_issues"].as_bool().unwrap_or(true);
    let full_name = info["full_name"].as_str().unwrap_or(&repo).to_string();
    let html_url = info["html_url"]
        .as_str()
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("https://github.com/{repo}"));
    let warning = if !is_private {
        "Cảnh báo bảo mật: Repo này đang để PUBLIC! Bất kỳ ai trên Internet đều có thể xem tên máy, IP và nội dung góp ý. Nên đổi sang PRIVATE repo riêng."
    } else if !has_issues {
        "Repo này đang tắt mục Issues. Hãy bật Issues hoặc chọn chế độ Lưu file JSON."
    } else {
        ""
    };
    Ok(json!({
        "ok": true,
        "repo": repo,
        "fullName": full_name,
        "private": is_private,
        "hasIssues": has_issues,
        "htmlUrl": html_url,
        "warning": warning
    }))
}

pub fn sync_to_github() -> Result<Value, String> {
    let repo = validate_github_repo(&config::read_ini(KEY_GH_REPO))?;
    let token = validate_github_token(&config::read_ini(KEY_GH_TOKEN))?;
    let group_by = validate_github_group_by(&config::read_ini(KEY_GH_GROUP_BY))?;
    let mode = validate_github_mode(&config::read_ini(KEY_GH_MODE))?;
    if repo.is_empty() || token.is_empty() {
        return Err("Vui lòng lưu Repo GitHub và Token trong Cấu hình trước khi đồng bộ.".into());
    }

    let local_dir = local_feedback_dir();
    let folder = config::read_ini(KEY_FOLDER);
    let mut map: HashMap<String, FeedbackEntry> = HashMap::new();
    read_dir_entries(&local_dir, &mut map);
    if !folder.is_empty() && win_fs::fast_path_exists(Path::new(&folder)) {
        read_dir_entries(Path::new(&folder), &mut map);
    }

    let synced_set: HashSet<String> = {
        let _g = SYNC_LOCK.lock();
        load_synced_vec(&local_dir).into_iter().collect()
    };

    let mut all: Vec<FeedbackEntry> = map.into_values().collect();
    all.sort_by(|a, b| a.created_at.cmp(&b.created_at));

    let skipped = all.iter().filter(|e| synced_set.contains(&e.id)).count();
    let pending: Vec<FeedbackEntry> = all
        .into_iter()
        .filter(|e| !synced_set.contains(&e.id))
        .collect();
    let total_pending = pending.len();

    let mut synced = 0usize;
    let mut failed = 0usize;
    let mut errors = Vec::new();
    for entry in pending.into_iter().take(50) {
        match deliver_to_github(&repo, &token, &group_by, &mode, &entry) {
            Ok(_) => {
                record_synced_id(&local_dir, &entry.id);
                synced += 1;
            }
            Err(err) => {
                failed += 1;
                if errors.len() < 5 {
                    errors.push(err);
                }
            }
        }
    }
    let remaining = total_pending.saturating_sub(synced);
    app_log::event(
        "INFO",
        "feedback_github_sync",
        json!({"synced": synced, "skipped": skipped, "failed": failed, "remaining": remaining}),
    );
    Ok(json!({
        "ok": true,
        "synced": synced,
        "skipped": skipped,
        "remaining": remaining,
        "failed": failed,
        "errors": errors
    }))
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
        "[Tentamus Lab Assistant v{}] {} ({}/5)\nChức năng: {} · Loại: {}\nNgười gửi: {} · Máy: {} · IP: {}\nNội dung: {}",
        entry.app_version,
        stars,
        entry.rating,
        feature_label(&entry.feature),
        category_label(&entry.category),
        who,
        if entry.computer_name.is_empty() { "—" } else { &entry.computer_name },
        if entry.local_ip.is_empty() { "—" } else { &entry.local_ip },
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
    github: Option<(&str, &str, &str, &str)>,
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

    let mut delivered_github = false;
    let mut github_url = String::new();
    if let Some((gh_repo, gh_token, gh_group_by, gh_mode)) = github {
        if !gh_repo.trim().is_empty() && !gh_token.trim().is_empty() {
            match deliver_to_github(gh_repo, gh_token, gh_group_by, gh_mode, &entry) {
                Ok(url) => {
                    delivered_github = true;
                    github_url = url;
                    record_synced_id(local_dir, &entry.id);
                }
                Err(e) => warnings.push(e),
            }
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
            "deliveredGithub": delivered_github,
            "warnings": warnings.len()
        }),
    );

    Ok(json!({
        "ok": true,
        "entry": entry,
        "deliveredLocal": true,
        "deliveredFolder": delivered_folder,
        "deliveredWebhook": delivered_webhook,
        "deliveredGithub": delivered_github,
        "githubUrl": github_url,
        "warnings": warnings
    }))
}

pub fn submit(body: &Value) -> Result<Value, String> {
    let folder = config::read_ini(KEY_FOLDER);
    let webhook = config::read_ini(KEY_WEBHOOK);
    let gh_repo = config::read_ini(KEY_GH_REPO);
    let gh_token = config::read_ini(KEY_GH_TOKEN);
    let gh_group_by = validate_github_group_by(&config::read_ini(KEY_GH_GROUP_BY))
        .unwrap_or_else(|_| "machine".to_string());
    let gh_mode = validate_github_mode(&config::read_ini(KEY_GH_MODE))
        .unwrap_or_else(|_| "issue".to_string());
    submit_with_targets(
        body,
        &local_feedback_dir(),
        Some(&folder),
        Some(&webhook),
        Some((&gh_repo, &gh_token, &gh_group_by, &gh_mode)),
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
    let mut machine_map: BTreeMap<(String, String), (usize, u64)> = BTreeMap::new();

    let synced_set: HashSet<String> = {
        let _g = SYNC_LOCK.lock();
        load_synced_vec(local_dir).into_iter().collect()
    };
    let mut unsynced_github_count = 0usize;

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
        let me = machine_map
            .entry((e.computer_name.clone(), e.local_ip.clone()))
            .or_insert((0, 0));
        me.0 += 1;
        me.1 += e.rating as u64;
        if !synced_set.contains(&e.id) {
            unsynced_github_count += 1;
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

    let by_machine: Vec<Value> = machine_map
        .into_iter()
        .map(|((computer_name, local_ip), (count, sum))| {
            let avg = ((sum as f64 / count as f64) * 100.0).round() / 100.0;
            json!({
                "computerName": computer_name,
                "localIp": local_ip,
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
    let gh_repo = config::read_ini(KEY_GH_REPO);
    let has_gh_token = !config::read_ini(KEY_GH_TOKEN).trim().is_empty();
    let gh_group_by = validate_github_group_by(&config::read_ini(KEY_GH_GROUP_BY))
        .unwrap_or_else(|_| "machine".to_string());
    let gh_mode = validate_github_mode(&config::read_ini(KEY_GH_MODE))
        .unwrap_or_else(|_| "issue".to_string());
    let machine_name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let local_ip = detect_local_ipv4();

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
        "byMachine": by_machine,
        "byCategory": by_category,
        "byDepartment": by_department,
        "sharedFolder": shared_folder,
        "sharedFolderOnline": shared_online,
        "hasWebhook": has_webhook,
        "githubRepo": gh_repo,
        "hasGithubToken": has_gh_token,
        "githubGroupBy": gh_group_by,
        "githubMode": gh_mode,
        "unsyncedGithubCount": unsynced_github_count,
        "machineName": machine_name,
        "localIp": local_ip,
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
            local_ip: "192.168.10.22".into(),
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
        assert!(sum["byMachine"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["computerName"] == "LAB-PC-02" && m["localIp"] == "192.168.10.22"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn github_validators_grouping_secrets_and_backward_compat_work() {
        assert_eq!(validate_github_repo("").unwrap(), "");
        assert_eq!(
            validate_github_repo("  VietNQ1985/tentamus-feedback  ").unwrap(),
            "VietNQ1985/tentamus-feedback"
        );
        assert!(validate_github_repo("only-one-part").is_err());
        assert!(validate_github_repo("bad/repo/extra").is_err());
        assert!(validate_github_repo("bad owner/repo").is_err());

        assert_eq!(validate_github_group_by("").unwrap(), "machine");
        assert_eq!(validate_github_group_by("IP").unwrap(), "ip");
        assert_eq!(validate_github_group_by("machine_ip").unwrap(), "machine_ip");
        assert!(validate_github_group_by("user").is_err());

        assert_eq!(validate_github_mode("").unwrap(), "issue");
        assert_eq!(validate_github_mode("FILE").unwrap(), "file");
        assert!(validate_github_mode("pr").is_err());

        assert_eq!(mask_token(""), "");
        assert_eq!(mask_token("short"), "••••");
        assert_eq!(mask_token("abcd1234wxyz"), "abcd••••wxyz");

        let e_both = FeedbackEntry {
            id: "11111111-2222-3333-4444-555555555555".into(),
            created_at: "2026-12-06T18:00:00+07:00".into(),
            app_version: config::APP_VERSION.into(),
            feature: "rawobs".into(),
            rating: 5,
            category: "praise".into(),
            comment: "Rất ổn định".into(),
            user_name: "An".into(),
            department: "QA".into(),
            computer_name: "QA-PC 01".into(),
            local_ip: "10.20.30.40".into(),
        };
        assert_eq!(machine_group_key(&e_both, "machine"), "PC-QA-PC_01");
        assert_eq!(machine_group_key(&e_both, "ip"), "IP-10.20.30.40");
        assert_eq!(
            machine_group_key(&e_both, "machine_ip"),
            "PC-QA-PC_01_IP-10.20.30.40"
        );

        let md = format_feedback_markdown(&e_both, "PC-QA-PC_01");
        assert!(md.contains("QA-PC 01"));
        assert!(md.contains("10.20.30.40"));
        assert!(md.contains("Quan trắc gốc"));
        assert!(md.contains("★★★★★ (5/5)"));

        let mut e_empty = e_both.clone();
        e_empty.computer_name.clear();
        assert_eq!(machine_group_key(&e_empty, "machine"), "IP-10.20.30.40");
        e_empty.local_ip.clear();
        assert_eq!(machine_group_key(&e_empty, "machine_ip"), "UNKNOWN");

        // Ensure synthetic GitHub PAT tokens are redacted from feedback comments
        let fake_ghp = concat!("gh", "p_0123456789abcdefghijKLMNOPQRST");
        let fake_pat = concat!("github", "_pat_11ABCDEFG_0123456789abcdefghij");
        let redacted = strip_secrets(&format!("token1={fake_ghp} token2={fake_pat}"));
        assert!(!redacted.contains("0123456789"));
        assert!(!redacted.contains("11ABCDEFG"));
        assert!(redacted.contains("[REDACTED_KEY]"));

        // Backward compatibility with v4.17.0 JSON lacking `localIp`
        let v417_json = r#"{
            "id":"abc","createdAt":"2026-12-06T10:00:00+07:00","appVersion":"4.17.0",
            "feature":"search","rating":5,"category":"praise","comment":"ok",
            "userName":"U","department":"CS","computerName":"CS-PC"
        }"#;
        let parsed: FeedbackEntry = serde_json::from_str(v417_json).unwrap();
        assert_eq!(parsed.local_ip, "");
        assert_eq!(parsed.computer_name, "CS-PC");
    }
}
