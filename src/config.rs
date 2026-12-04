use parking_lot::Mutex;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const PORT: u16 = 47892;
pub const APP_VERSION: &str = "4.4.1";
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

pub fn write_ini(key: &str, value: &str) {
    let _g = lock().lock();
    let path = config_path();
    let mut lines: Vec<String> = match fs::read_to_string(&path) {
        Ok(raw) => raw
            .trim_start_matches('\u{feff}')
            .lines()
            .map(|s| s.trim_end_matches('\r').to_string())
            .collect(),
        Err(_) => vec!["[Settings]".to_string()],
    };
    if lines.is_empty() {
        lines.push("[Settings]".to_string());
    }
    let prefix = format!("{}=", key.to_ascii_lowercase());
    let mut found = false;
    for line in &mut lines {
        if line.to_ascii_lowercase().starts_with(&prefix) {
            *line = format!("{}={}", key, value);
            found = true;
            break;
        }
    }
    if !found {
        lines.push(format!("{}={}", key, value));
    }
    let out = format!("\u{feff}{}\r\n", lines.join("\r\n"));
    let _ = fs::write(&path, out.as_bytes());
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

const DEFAULT_LABELS: [&str; 3] = ["Trích xuất KQ", "Đối chiếu Arito", "Tóm tắt file"];
const DEFAULT_PROMPTS: [&str; 3] = [
    "Trích xuất toàn bộ chỉ tiêu, kết quả kiểm nghiệm, Report result, đơn vị, phương pháp và LOD/LOQ trong tài liệu này thành bảng gọn gàng.",
    "Đối chiếu TỪNG CHỈ TIÊU một của mã mẫu trên lưới Arito ERP với đúng chỉ tiêu tương ứng trong tài liệu đang xem.\nBẮT BUỘC đối chiếu đầy đủ cả: KQ ghi nhận với Result trên sổ, VÀ cột Biểu diễn kết quả (bd_ket_qua) trên Arito với cột Report result (hoặc kết quả biểu diễn) trên sổ, cùng LOD/LOQ và Phương pháp.\nTrình bày 1 bảng Markdown gồm các cột: Chỉ tiêu | KQ & Biểu diễn KQ (Arito) | Result & Report result (Sổ) | LOD/LOQ (Arito vs Sổ) | Phương pháp | Trạng thái.\nTrong cột Trạng thái ghi rõ KHỚP, SAI LỆCH (nêu rõ lệch ở KQ, Biểu diễn KQ / Report result, LOD/LOQ hay PP và giá trị đúng theo sổ), hoặc KHÔNG CÓ TRONG FILE.",
    "Tóm tắt ngắn gọn các thông tin chính của tài liệu này (mã mẫu, ngày phân tích, kết quả nổi bật, lưu ý nếu có).",
];

pub fn get_quick_prompts() -> Vec<QuickPrompt> {
    (0..3)
        .map(|i| {
            let idx = i + 1;
            let lbl = read_ini(&format!("Prompt{}Label", idx));
            let txt = unescape_ini_multiline(&read_ini(&format!("Prompt{}Text", idx)));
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
                is_compare: i == 1,
            }
        })
        .collect()
}

pub fn default_quick_prompts() -> Vec<QuickPrompt> {
    (0..3)
        .map(|i| QuickPrompt {
            label: DEFAULT_LABELS[i].to_string(),
            prompt: DEFAULT_PROMPTS[i].to_string(),
            is_compare: i == 1,
        })
        .collect()
}
