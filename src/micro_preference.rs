//! Separate opt-in for each Windows profile. A missing or damaged file is offline.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn under(root: &Path, preview: bool) -> PathBuf {
    root.join("Tentamus Lab Assistant/ui").join(if preview {
        "micro-ocr-local.json"
    } else {
        "micro-ocr.json"
    })
}
fn path() -> Result<PathBuf, String> {
    let root = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|v| !v.is_empty())
                .map(|p| PathBuf::from(p).join("AppData/Local"))
        })
        .filter(|p| p.is_absolute())
        .ok_or("Không tìm được thư mục cấu hình của tài khoản Windows.")?;
    Ok(under(&root, crate::config::LOCAL_PREVIEW))
}
fn read(file: &Path) -> bool {
    std::fs::read(file)
        .ok()
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .is_some_and(|v| v["enabled"] == true)
}
pub fn enabled() -> bool {
    path().is_ok_and(|file| read(&file))
}
fn write(file: &Path, body: &Value) -> Result<Value, String> {
    let enabled = body["enabled"]
        .as_bool()
        .ok_or("Tùy chọn Gemini phải là bật hoặc tắt.")?;
    crate::storage::atomic_write(file, json!({"enabled":enabled}).to_string().as_bytes())?;
    Ok(json!({"ok":true,"enabled":enabled}))
}
pub fn save(body: &Value) -> Result<Value, String> {
    write(&path()?, body)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_in_is_isolated_and_fails_closed() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let a = under(&root.join("alice"), true);
        assert!(!read(&a));
        assert!(write(&a, &json!({"enabled":"true"})).is_err());
        write(&a, &json!({"enabled":true})).unwrap();
        assert!(read(&a));
        assert!(!read(&under(&root.join("bob"), true)));
        assert!(!read(&under(&root.join("alice"), false)));
        write(&a, &json!({"enabled":false})).unwrap();
        assert!(!read(&a));
        std::fs::write(&a, b"{broken").unwrap();
        assert!(!read(&a));
        std::fs::remove_dir_all(root).unwrap();
    }
}
