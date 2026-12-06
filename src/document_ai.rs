//! Per-function opt-in and editable prompts, kept with portable local settings.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
pub const KEY: &str = "DocumentAiSettings";
pub const REPORT_PROMPT:&str="Đọc nguyên văn báo cáo để đặt tên file: giữ số báo cáo, tên khách hàng, ngày, số xe, mã TFR và mã số thuế. Không tự sửa hay suy đoán mã. Nội dung không rõ phải đánh dấu uncertain=true.";
pub const EXCEL_PROMPT:&str="Chọn sheet hồ sơ thử nghiệm cần in và gợi ý tên PDF dựa trên mã mẫu, chỉ tiêu có kết quả. Ưu tiên vùng in đã lưu trong Excel. Không tính lại kết quả hoặc bịa mã mẫu. Hồ sơ kim loại: {mã mẫu}_{các chỉ tiêu}_Testing record.pdf; hồ sơ béo: {các mã mẫu}_FAT_RECORD.pdf. Khi chưa chắc chắn, trả uncertain=true.";
pub const PDF_PROMPT:&str="Đọc hồ sơ thử nghiệm PDF và gợi ý tên theo mã mẫu cùng các chỉ tiêu có kết quả. Hồ sơ kim loại: {mã mẫu}_{các chỉ tiêu}_Testing record.pdf; hồ sơ béo: {các mã mẫu}_FAT_RECORD.pdf. Giữ đủ mã mẫu trong hồ sơ. Không bịa mã hoặc dùng tên file hiện tại thay cho nội dung. Chưa rõ thì trả uncertain=true.";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    pub enabled: bool,
    pub prompt: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Settings {
    pub excel: Function,
    pub record_pdf: Function,
    pub report_prompt: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            excel: Function {
                enabled: false,
                prompt: EXCEL_PROMPT.into(),
            },
            record_pdf: Function {
                enabled: false,
                prompt: PDF_PROMPT.into(),
            },
            report_prompt: REPORT_PROMPT.into(),
        }
    }
}
pub fn merge(current: &Settings, patch: &Value) -> Result<Settings, String> {
    let object = patch
        .as_object()
        .ok_or("Thiết lập Gemini phải là JSON object.")?;
    let mut value = json!(current);
    for (key, content) in object {
        match key.as_str() {
            "excel" | "recordPdf" => {
                let fields = content
                    .as_object()
                    .ok_or("Thiết lập chức năng Gemini không hợp lệ.")?;
                for (name, data) in fields {
                    match name.as_str() {
                        "enabled" if data.is_boolean() => (),
                        "prompt" if data.as_str().is_some() => (),
                        _ => return Err(format!("Thiết lập Gemini không hợp lệ: {key}.{name}")),
                    }
                    value[key][name] = data.clone();
                }
            }
            "reportPrompt" if content.is_string() => value[key] = content.clone(),
            _ => return Err(format!("Thiết lập Gemini không hỗ trợ: {key}")),
        }
    }
    let parsed: Settings = serde_json::from_value(value).map_err(|e| e.to_string())?;
    for text in [
        &parsed.excel.prompt,
        &parsed.record_pdf.prompt,
        &parsed.report_prompt,
    ] {
        if text.trim().is_empty() || text.len() > 16000 || text.contains('\0') {
            return Err("Prompt phải có nội dung, không chứa NUL và tối đa 16.000 byte.".into());
        }
    }
    Ok(parsed)
}
pub fn from_raw(raw: &str) -> Settings {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| merge(&Settings::default(), &v).ok())
        .unwrap_or_default()
}
pub fn load() -> Settings {
    from_raw(&crate::config::read_ini(KEY))
}
pub fn save(patch: &Value) -> Result<Value, String> {
    let raw = crate::config::patch_ini_value(KEY, |raw| {
        serde_json::to_string(&merge(&from_raw(raw), patch)?).map_err(|e| e.to_string())
    })?;
    Ok(json!({"ok":true,"documentAi":from_raw(&raw)}))
}
pub fn enabled(body: &Value, function: &Function) -> Result<bool, String> {
    match body.get("useGemini") {
        None => Ok(function.enabled),
        Some(v) => v.as_bool().ok_or("useGemini phải là true/false.".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompts_and_opt_in_are_independent_and_strict() {
        let a = merge(
            &Settings::default(),
            &json!({"excel":{"enabled":true,"prompt":"Tên {mã mẫu}\nĐọc đúng vùng in"}}),
        )
        .unwrap();
        let b = merge(&a, &json!({"recordPdf":{"enabled":true}})).unwrap();
        assert_eq!(b.excel.prompt, a.excel.prompt);
        assert!(b.record_pdf.enabled);
        assert_eq!(b.report_prompt, REPORT_PROMPT);
        assert!(merge(&b, &json!({"excel":{"enabled":"false"}})).is_err());
        assert!(merge(&b, &json!({"reportPrompt":""})).is_err());
        assert!(!enabled(&json!({"useGemini":false}), &a.excel).unwrap());
        assert!(enabled(&json!({"useGemini":"false"}), &a.excel).is_err());
    }
}
