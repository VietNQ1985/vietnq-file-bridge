//! Presentation choices stored with the user's portable application configuration.
use parking_lot::Mutex;
use serde_json::{json, Value};
static LOCK: Mutex<()> = Mutex::new(());
pub const KEY: &str = "WorkspacePreferences";
pub fn defaults() -> Value {
    json!({"hiddenFeatures":[],"lastTab":"esign","lastPdfTab":"rename","lastSettingsTab":"gen","sidebarCollapsed":false})
}
pub fn merge(current: &Value, patch: &Value) -> Result<Value, String> {
    let object = patch
        .as_object()
        .ok_or("Cấu hình màn hình phải là JSON object.")?;
    let mut next = current.clone();
    for (key, value) in object {
        match key.as_str() {
            "hiddenFeatures" => {
                let list = value
                    .as_array()
                    .filter(|a| a.len() <= 16)
                    .ok_or("Danh sách chức năng không hợp lệ.")?;
                let mut unique = Vec::<String>::new();
                for entry in list {
                    let name = entry.as_str().ok_or("Tên chức năng không hợp lệ.")?;
                    if ![
                        "search", "rawobs", "m1a", "tool", "sign", "merge", "rename", "records",
                        "micro", "gemini", "explorer",
                    ]
                    .contains(&name)
                    {
                        return Err(format!("Chức năng không hợp lệ: {name}"));
                    }
                    if !unique.iter().any(|s| s == name) {
                        unique.push(name.to_owned());
                    }
                }
                next[key] = json!(unique);
            }
            "lastTab" | "lastPdfTab" | "lastSettingsTab" => {
                let value = value.as_str().ok_or("Tên màn hình không hợp lệ.")?;
                let allowed: &[&str] = match key.as_str() {
                    "lastTab" => &["search", "explorer", "rawobs", "m1a", "tool", "esign", "settings"],
                    "lastPdfTab" => &["sign", "merge", "rename", "records", "micro"],
                    _ => &["gen", "features", "prompts", "ocr", "backup", "ext"],
                };
                if !allowed.contains(&value) {
                    return Err(format!("Màn hình không hợp lệ: {value}"));
                }
                next[key] = json!(value);
            }
            "sidebarCollapsed" => {
                next[key] = json!(value
                    .as_bool()
                    .ok_or("Thiết lập thanh bên phải là true/false.")?)
            }
            _ => return Err(format!("Thiết lập màn hình không hợp lệ: {key}")),
        }
    }
    Ok(next)
}
pub fn from_raw(raw: &str) -> Value {
    serde_json::from_str(raw)
        .ok()
        .and_then(|v| merge(&defaults(), &v).ok())
        .unwrap_or_else(defaults)
}
pub fn load() -> Value {
    let _guard = LOCK.lock();
    from_raw(&crate::config::read_ini(KEY))
}
pub fn save(patch: &Value) -> Result<Value, String> {
    let _guard = LOCK.lock();
    let raw = crate::config::patch_ini_value(KEY, |current| {
        Ok(merge(&from_raw(current), patch)?.to_string())
    })?;
    Ok(json!({"ok":true,"workspace":from_raw(&raw)}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_and_last_screen_are_independent_patches() {
        let a = merge(
            &defaults(),
            &json!({"hiddenFeatures":["sign","rawobs","rename","sign"],"lastPdfTab":"records"}),
        )
        .unwrap();
        let b = merge(
            &a,
            &json!({"lastTab":"rawobs","lastSettingsTab":"features"}),
        )
        .unwrap();
        assert_eq!(b["hiddenFeatures"], json!(["sign", "rawobs", "rename"]));
        assert_eq!(b["lastTab"], "rawobs");
        assert_eq!(b["lastPdfTab"], "records");
        let c = merge(
            &b,
            &json!({"hiddenFeatures":["micro"],"lastPdfTab":"micro"}),
        )
        .unwrap();
        assert_eq!(c["hiddenFeatures"], json!(["micro"]));
        assert_eq!(c["lastPdfTab"], "micro");
        assert_eq!(from_raw(&b.to_string()), b);
        assert!(merge(&b, &json!({"lastPdfTab":"<script>"})).is_err());
        assert!(merge(&b, &json!({"hiddenFeatures":["settings"]})).is_err());
        assert!(merge(&b, &json!({"sidebarCollapsed":"yes"})).is_err());
        assert_eq!(from_raw("broken"), defaults());
    }
}
