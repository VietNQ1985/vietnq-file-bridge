use parking_lot::Mutex;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const LOCAL_PREVIEW: bool = cfg!(feature = "local-preview");
pub const PORT: u16 = if LOCAL_PREVIEW { 47893 } else { 47892 };
pub const APP_VERSION: &str = "4.20.28";
pub const APP_COPYRIGHT: &str = "© 2026 VietNQ · Tentamus Vietnam";
pub const DEFAULT_TEMPLATE_FOLDER: &str = r"Z:\Sample Code 2026\26-000006\SG-LSG-HL";
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.5-flash-lite";
pub const DEFAULT_GITHUB_REPO: &str = "VietNQ1985/vietnq-file-bridge";

static INI_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn lock() -> &'static Mutex<()> {
    INI_LOCK.get_or_init(|| Mutex::new(()))
}

pub fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    base_dir().join("config.ini")
}

pub fn read_ini(key: &str) -> String {
    let _g = lock().lock();
    let path = config_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return String::new();
    };
    read_value(&raw,key)
}
pub fn read_value(raw:&str,key:&str)->String{
    let content = raw.trim_start_matches('\u{feff}');
    let prefix = format!("{}=", key.to_ascii_lowercase());
    for line in content.lines() {
        let l = line.trim_end_matches('\r');
        if l.to_ascii_lowercase().starts_with(&prefix) {
            return l[key.len() + 1..].trim().to_string();
        }
    }
    String::new()
}
pub fn snapshot_bundle(path:&Path,rules_path:&Path)->Result<(Option<Vec<u8>>,Option<Vec<u8>>),String>{
    let _guard=lock().lock();
    Ok((optional_bytes(path)?,optional_bytes(rules_path)?))
}

pub fn write_ini(key: &str, value: &str) {
    if let Err(error) = update_ini(&[(key.into(), value.into())]) {
        crate::app_log::event("ERROR", "config_save_failed", serde_json::json!({"error":error}));
    }
}

pub fn update_ini(updates: &[(String, String)]) -> Result<(), String> {
    save_bundle(&config_path(), updates, None)
}
pub fn patch_ini_value(key:&str,transform:impl FnOnce(&str)->Result<String,String>)->Result<String,String>{
    let _guard=lock().lock();
    let path=config_path();
    let before=optional_bytes(&path)?;
    let raw=std::str::from_utf8(before.as_deref().unwrap_or_default()).map_err(|_|"config.ini không phải UTF-8.")?;
    let current=read_value(raw,key);
    let next=transform(&current)?;
    if next!=current{save_bundle_locked(&path,&[(key.to_owned(),next.clone())],None)?;}
    Ok(next)
}

fn optional_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}
fn prepare_ini(previous: Option<&[u8]>, updates: &[(String, String)]) -> Result<Vec<u8>, String> {
    let raw = std::str::from_utf8(previous.unwrap_or_default()).map_err(|_| "config.ini không phải UTF-8.")?;
    let mut lines: Vec<String> = raw.trim_start_matches('\u{feff}').lines().map(|s| s.trim_end_matches('\r').to_owned()).collect();
    if lines.is_empty() { lines.push("[Settings]".into()); }
    for (key, value) in updates {
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || value.contains(['\r','\n','\0']) {
            return Err(format!("Giá trị cấu hình {key} không hợp lệ."));
        }
        let prefix = format!("{}=", key.to_ascii_lowercase());
        let first = lines.iter().position(|s| s.to_ascii_lowercase().starts_with(&prefix));
        lines.retain(|s| !s.to_ascii_lowercase().starts_with(&prefix));
        lines.insert(first.unwrap_or(lines.len()).min(lines.len()), format!("{key}={value}"));
    }
    Ok(format!("\u{feff}{}\r\n", lines.join("\r\n")).into_bytes())
}

/// Validate and back up both files before committing. A failed rules write
/// restores the exact prior INI bytes; all writers share this lock.
pub fn save_bundle(path: &Path, updates: &[(String, String)], rules: Option<(&Path, &[u8])>) -> Result<(), String> {
    let _guard = lock().lock();
    save_bundle_locked(path,updates,rules)
}
pub fn patch_rules(path:&Path, updates:&[(String,String)], rules_path:&Path, transform:impl FnOnce(Option<&[u8]>)->Result<Vec<u8>,String>) -> Result<(),String> {
    let _guard=lock().lock();
    let current=optional_bytes(rules_path)?;
    let next=transform(current.as_deref())?;
    save_bundle_locked(path,updates,Some((rules_path,&next)))
}
fn save_bundle_locked(path:&Path, updates:&[(String,String)], rules:Option<(&Path,&[u8])>) -> Result<(),String> {
    let before = optional_bytes(path)?;
    let next = prepare_ini(before.as_deref(), updates)?;
    let old_rules = match rules { Some((path, _)) => optional_bytes(path)?, None => None };
    if !updates.is_empty() {
        if let Some(bytes) = &before { crate::storage::atomic_write(&path.with_extension("ini.bak"), bytes)?; }
    }
    if let (Some((path, _)), Some(bytes)) = (rules, old_rules.as_ref()) {
        crate::storage::atomic_write(&path.with_extension("json.bak"), bytes)?;
    }
    if !updates.is_empty() { crate::storage::atomic_write(path, &next)?; }
    if let Some((rules_path, bytes)) = rules {
        if let Err(error) = crate::storage::atomic_write(rules_path, bytes) {
            if !updates.is_empty() {
                let rollback = match before { Some(bytes) => crate::storage::atomic_write(path, &bytes), None => fs::remove_file(path).map_err(|e| e.to_string()) };
                if let Err(restore_error) = rollback {
                    crate::app_log::event("ERROR", "config_rollback_failed", serde_json::json!({"error":restore_error}));
                    return Err(format!("Không ghi được rules ({error}); phục hồi config lỗi ({restore_error}). Dùng bản .bak để phục hồi."));
                }
            }
            return Err(format!("Không ghi được rules; đã giữ cấu hình cũ: {error}"));
        }
    }
    for (key, value) in updates {
        if key.eq_ignore_ascii_case("GeminiApiKey") { crate::app_log::register_secret(value); }
    }
    Ok(())
}

pub fn get_template_folder() -> String {
    let v = read_ini("TemplateFolder");
    if v.is_empty() {
        DEFAULT_TEMPLATE_FOLDER.to_string()
    } else {
        v
    }
}

pub fn get_gemini_model() -> String {
    let v = read_ini("GeminiModel");
    if v.is_empty() {
        DEFAULT_GEMINI_MODEL.to_string()
    } else {
        v
    }
}

pub fn get_github_repo() -> String {
    let v = read_ini("GitHubRepo");
    if v.is_empty() {
        DEFAULT_GITHUB_REPO.to_string()
    } else {
        v
    }
}

pub fn get_show_autofill() -> bool {
    let v = read_ini("ShowAutoFill").to_ascii_lowercase();
    v != "0" && v != "false"
}

pub fn get_open_mode() -> String {
    let v = read_ini("OpenMode").to_ascii_lowercase();
    match v.as_str() {
        "popup" | "monitor2" | "both" => v,
        _ => "both".to_string(),
    }
}

pub fn mask_key(key: &str) -> String {
    let k = key.trim();
    if k.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = k.chars().collect();
    if chars.len() <= 8 {
        return "*".repeat(chars.len());
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{}...{}", head, tail)
}

pub fn escape_ini_multiline(s: &str) -> String {
    s.replace("\r\n", "\\n").replace('\n', "\\n").replace('\r', "")
}

pub fn unescape_ini_multiline(s: &str) -> String {
    s.replace("\\r\\n", "\n").replace("\\n", "\n")
}

#[derive(Debug, Clone, Serialize)]
pub struct QuickPrompt {
    pub label: String,
    pub prompt: String,
    #[serde(rename = "isCompare")]
    pub is_compare: bool,
}

// Slot 3 remains Summary so existing Prompt3Label/Text customizations survive.
const DEFAULT_LABELS: [&str; 4] = ["Trích xuất KQ", "Đối chiếu Arito", "Tóm tắt file", "Đối chiếu tất cả file mẫu"];
const DEFAULT_PROMPTS: [&str; 4] = [
    "Trích xuất toàn bộ chỉ tiêu, kết quả kiểm nghiệm, Report result, đơn vị, phương pháp và LOD/LOQ trong tài liệu này thành bảng gọn gàng.",
    "Đối chiếu TỪNG CHỈ TIÊU một của mã mẫu trên lưới Arito ERP với đúng chỉ tiêu tương ứng trong tài liệu đang xem.\nBẮT BUỘC đối chiếu đầy đủ cả: KQ ghi nhận với Result trên sổ, VÀ cột Biểu diễn kết quả (bd_ket_qua) trên Arito với cột Report result (hoặc kết quả biểu diễn) trên sổ, cùng LOD/LOQ và Phương pháp.\nTrình bày 1 bảng Markdown gồm các cột: Chỉ tiêu | KQ & Biểu diễn KQ (Arito) | Result & Report result (Sổ) | LOD/LOQ (Arito vs Sổ) | Phương pháp | Trạng thái.\nTrong cột Trạng thái ghi rõ KHỚP, SAI LỆCH (nêu rõ lệch ở KQ, Biểu diễn KQ / Report result, LOD/LOQ hay PP và giá trị đúng theo sổ), hoặc KHÔNG CÓ TRONG FILE.",
    "Tóm tắt ngắn gọn các thông tin chính của tài liệu này (mã mẫu, ngày phân tích, kết quả nổi bật, lưu ý nếu có).",
    "Đối chiếu TỪNG CHỈ TIÊU của mã mẫu trên lưới Arito ERP với TẤT CẢ file có chữ record trong tên của mẫu. Đối chiếu KQ ghi nhận với Result, Biểu diễn KQ (bd_ket_qua) với Report result, cùng LOD/LOQ và phương pháp.\nTrình bày một bảng Markdown: Chỉ tiêu | KQ & Biểu diễn KQ (Arito) | Result & Report result (Sổ) | LOD/LOQ (Arito vs Sổ) | Phương pháp | File & Trang | Trạng thái. Ghi KHỚP, SAI LỆCH (nêu rõ mục lệch và giá trị đúng theo sổ) hoặc KHÔNG CÓ TRONG FILE. Không suy đoán khi thiếu chứng cứ.",
];

pub fn get_quick_prompts() -> Vec<QuickPrompt> {
    quick_prompts_from(read_ini)
}

pub fn quick_prompts_from(mut read:impl FnMut(&str)->String) -> Vec<QuickPrompt> {
    (0..4)
        .map(|i| {
            let idx = i + 1;
            let lbl = read(&format!("Prompt{}Label", idx));
            let mut txt = unescape_ini_multiline(&read(&format!("Prompt{}Text", idx)));
            // Bulk comparison previously shared Prompt2; retain that behavior
            // until its new independent prompt has been saved.
            if i==3 && txt.trim().is_empty() {txt=unescape_ini_multiline(&read("Prompt2Text"));}
            QuickPrompt {
                label: if lbl.trim().is_empty() {
                    DEFAULT_LABELS[i].to_string()
                } else {
                    lbl
                },
                prompt: if txt.trim().is_empty() {
                    DEFAULT_PROMPTS[i].to_string()
                } else {
                    txt
                },
                is_compare: i == 1 || i == 3,
            }
        })
        .collect()
}

pub fn default_quick_prompts() -> Vec<QuickPrompt> {
    (0..4)
        .map(|i| QuickPrompt {
            label: DEFAULT_LABELS[i].to_string(),
            prompt: DEFAULT_PROMPTS[i].to_string(),
            is_compare: i == 1 || i == 3,
        })
        .collect()
}

#[cfg(test)]
mod quick_prompt_tests {
    use super::*;
    #[test]
    fn four_prompts_preserve_legacy_summary_and_custom_bulk_instructions() {
        let legacy=std::collections::HashMap::from([("Prompt2Text","CUSTOM COMPARE\\nSECOND LINE"),("Prompt3Label","My summary"),("Prompt3Text","CUSTOM SUMMARY")]);
        let read=|key:&str|legacy.get(key).copied().unwrap_or("").to_string();
        let p=quick_prompts_from(read);
        assert_eq!(p.len(),4);assert_eq!(p[2].label,"My summary");assert_eq!(p[2].prompt,"CUSTOM SUMMARY");
        assert_eq!(p[3].prompt,"CUSTOM COMPARE\nSECOND LINE");assert!(p[3].is_compare);
        let p=quick_prompts_from(|key|if key=="Prompt4Text"{"INDEPENDENT BULK".into()}else{read(key)});
        assert_eq!(p[1].prompt,"CUSTOM COMPARE\nSECOND LINE");assert_eq!(p[3].prompt,"INDEPENDENT BULK");
        assert_eq!(default_quick_prompts().len(),4);
    }
}
