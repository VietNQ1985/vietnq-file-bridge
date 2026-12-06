//! Versioned configuration transfer. No caches, ERP data or machine startup keys.
use crate::{app_log, config, pdf_renamer, rename_rules::Rules};
use serde_json::{json, Value};
use std::path::Path;

const FORMAT: &str = "tentamus-lab-assistant-config";
const PORTABLE_FIELDS: &[&str] = &[
    "templateFolder",
    "templateFile",
    "model",
    "showAutoFill",
    "openMode",
    "githubRepo",
    "quickPrompts",
    "documentAi",
    "recordTemplates",
    "rawObservationSources",
    "feedbackFolder",
    "feedbackWebhookUrl",
    "feedbackGithubRepo",
    "feedbackGithubGroupBy",
    "feedbackGithubMode",
];
fn text<'a>(
    value: &'a Value,
    name: &str,
    max: usize,
    multiline: bool,
) -> Result<Option<&'a str>, String> {
    let Some(value) = value.get(name) else {
        return Ok(None);
    };
    let value = value
        .as_str()
        .ok_or_else(|| format!("{name} phải là chuỗi văn bản."))?;
    if value.len() > max || value.contains('\0') || (!multiline && value.contains(['\r', '\n'])) {
        return Err(format!("{name} quá dài hoặc chứa ký tự không hợp lệ."));
    }
    Ok(Some(value))
}
fn boolean(value: &Value, name: &str) -> Result<Option<bool>, String> {
    value
        .get(name)
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| format!("{name} phải là true/false."))
        })
        .transpose()
}
fn updates(value: &Value) -> Result<Vec<(String, String)>, String> {
    if !value.is_object() {
        return Err("Cấu hình phải là đối tượng JSON.".into());
    }
    let mut output = Vec::new();
    for (field, ini) in [
        ("templateFolder", "TemplateFolder"),
        ("templateFile", "TemplateFile"),
    ] {
        if let Some(v) = text(value, field, 32768, false)? {
            output.push((ini.into(), v.trim().trim_matches('"').into()));
        }
    }
    if let Some(v) = text(value, "model", 160, false)? {
        let v = v.trim();
        if !v.is_empty()
            && !v
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            return Err("Tên model không hợp lệ.".into());
        }
        if !v.is_empty() {
            output.push(("GeminiModel".into(), v.into()));
        }
    }
    if let Some(v) = text(value, "apiKey", 1024, false)? {
        if !v.trim().is_empty() {
            output.push(("GeminiApiKey".into(), v.trim().into()));
        }
    }
    if boolean(value, "clearKey")? == Some(true) {
        output.retain(|(k, _)| k != "GeminiApiKey");
        output.push(("GeminiApiKey".into(), String::new()));
    }
    if let Some(v) = boolean(value, "showAutoFill")? {
        output.push(("ShowAutoFill".into(), if v { "1" } else { "0" }.into()));
    }
    if let Some(v) = text(value, "openMode", 20, false)? {
        if !["both", "popup", "monitor2"].contains(&v) {
            return Err("Chế độ mở Arito không hợp lệ.".into());
        }
        output.push(("OpenMode".into(), v.into()));
    }
    if let Some(v) = text(value, "githubRepo", 200, false)? {
        let parts: Vec<_> = v.trim().split('/').collect();
        if parts.len() != 2
            || parts.iter().any(|p| {
                p.is_empty()
                    || !p
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
            })
        {
            return Err("GitHub repo phải có dạng owner/repo.".into());
        }
        output.push(("GitHubRepo".into(), v.trim().into()));
    }
    if let Some(templates)=value.get("recordTemplates"){let parsed=crate::record_templates::validate(templates).map_err(|e|e.to_string())?;output.push((crate::record_templates::KEY.into(),serde_json::to_string(&parsed).map_err(|e|e.to_string())?));}
    if let Some(sources)=value.get("rawObservationSources"){let parsed=crate::raw_observations::validate(sources)?;output.push((crate::raw_observations::KEY.into(),serde_json::to_string(&parsed).map_err(|e|e.to_string())?));}
    if let Some(v) = text(value, "feedbackFolder", 1024, false)? {
        output.push((crate::feedback::KEY_FOLDER.into(), crate::feedback::validate_folder(v)?));
    }
    if let Some(v) = text(value, "feedbackWebhookUrl", 1024, false)? {
        output.push((crate::feedback::KEY_WEBHOOK.into(), crate::feedback::validate_webhook(v)?));
    }
    if let Some(v) = text(value, "feedbackGithubRepo", 200, false)? {
        output.push((crate::feedback::KEY_GH_REPO.into(), crate::feedback::validate_github_repo(v)?));
    }
    if let Some(v) = text(value, "feedbackGithubGroupBy", 32, false)? {
        output.push((crate::feedback::KEY_GH_GROUP_BY.into(), crate::feedback::validate_github_group_by(v)?));
    }
    if let Some(v) = text(value, "feedbackGithubMode", 32, false)? {
        output.push((crate::feedback::KEY_GH_MODE.into(), crate::feedback::validate_github_mode(v)?));
    }
    if let Some(patch)=value.get("documentAi"){output.push((crate::document_ai::KEY.into(),serde_json::to_string(&crate::document_ai::merge(&crate::document_ai::load(),patch)?).map_err(|e|e.to_string())?));}
    let defaults = json!(config::default_quick_prompts());
    let prompts = if boolean(value, "resetPrompts")? == Some(true) {
        Some(&defaults)
    } else {
        value.get("quickPrompts")
    };
    if let Some(prompts) = prompts {
        let prompts = prompts
            .as_array()
            .filter(|p| p.len() == 3)
            .ok_or("Cần đúng 3 prompt nhanh.")?;
        for (index, prompt) in prompts.iter().enumerate() {
            let label = text(prompt, "label", 150, false)?.ok_or("Thiếu tên nút prompt.")?;
            let content = text(prompt, "prompt", 30000, true)?.ok_or("Thiếu nội dung prompt.")?;
            output.push((format!("Prompt{}Label", index + 1), label.trim().into()));
            output.push((
                format!("Prompt{}Text", index + 1),
                config::escape_ini_multiline(content.trim()),
            ));
        }
    }
    for name in ["autoStart", "clearOcrCache", "clearFileCache", "clearRecordCache"] {
        boolean(value, name)?;
    }
    Ok(output)
}
fn ui_preferences(value: &Value) -> Result<Value, String> {
    if value.is_null() {
        return Ok(json!({}));
    }
    let object = value
        .as_object()
        .ok_or("Thiết lập giao diện phải là JSON object.")?;
    let mut result = serde_json::Map::new();
    for (key, value) in object {
        if !["viewAll", "overwrite", "createMissing"].contains(&key.as_str()) {
            return Err(format!("Thiết lập giao diện không hỗ trợ: {key}"));
        }
        result.insert(
            key.clone(),
            json!(value
                .as_bool()
                .ok_or("Thiết lập giao diện phải là true/false.")?),
        );
    }
    Ok(Value::Object(result))
}
pub fn save_settings(body: &Value) -> Result<Value, String> {
    let values = updates(body)?;
    let rules = body.get("pdfRules").map(Rules::from_value).transpose()?;
    let bytes = rules
        .as_ref()
        .map(serde_json::to_vec_pretty)
        .transpose()
        .map_err(|e| e.to_string())?;
    let rules_path = pdf_renamer::rules_path();
    if let Some(patch) = body.get("pdfOcr") {
        if rules.is_some() {
            return Err("Chỉ gửi pdfOcr hoặc pdfRules trong một lần lưu.".into());
        }
        config::patch_rules(&config::config_path(), &values, &rules_path, |current| {
            merge_ocr_patch(current, patch)
        })?;
    } else {
        config::save_bundle(
            &config::config_path(),
            &values,
            bytes.as_ref().map(|b| (rules_path.as_path(), b.as_slice())),
        )?;
    }
    if values
        .iter()
        .any(|(key, _)| key == "GeminiApiKey" || key == "GeminiModel")
    {
        crate::gemini::clear_model_cache();
    }
    let mut warnings = Vec::new();
    if let Some(enabled) = body["autoStart"].as_bool() {
        crate::win_fs::set_autostart(enabled);
        if crate::win_fs::is_autostart_enabled() != enabled {
            warnings.push("Đã lưu cấu hình, nhưng Windows chưa chấp nhận thiết lập tự khởi động.");
        }
    }
    if body["clearOcrCache"] == true {
        crate::gemini::clear_all_ocr_cache();
        if pdf_renamer::clear_ocr_cache().1 > 0 {
            warnings.push("Một số cache OCR đang được dùng, chưa xóa được.");
        }
    }
    if body["clearFileCache"] == true {
        crate::file_cache::clear_all();
    }
    if body["clearRecordCache"] == true {
        crate::testing_records::clear_record_cache();
    }
    app_log::event(
        "INFO",
        "config_saved",
        json!({"fieldCount":values.len(),"pdfRules":rules.is_some()||body.get("pdfOcr").is_some(),"warnings":warnings.len()}),
    );
    Ok(json!({"ok":true,"quickPrompts":config::get_quick_prompts(),"warnings":warnings}))
}
fn merge_ocr_patch(current: Option<&[u8]>, patch: &Value) -> Result<Vec<u8>, String> {
    let object = patch
        .as_object()
        .ok_or("Thiết lập OCR phải là JSON object.")?;
    let mut value = match current {
        Some(bytes) => {
            serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
                .map_err(|_| "Không đọc được rules hiện tại.")?
        }
        None => json!(Rules::default()),
    };
    for (key, content) in object {
        if ![
            "ocr_provider",
            "gemini_timeout_secs",
            "gemini_max_pages",
            "ocr_cache_enabled",
        ]
        .contains(&key.as_str())
        {
            return Err(format!("Thiết lập OCR không hỗ trợ: {key}"));
        }
        value[key] = content.clone();
    }
    serde_json::to_vec_pretty(&Rules::from_value(&value)?).map_err(|e| e.to_string())
}
fn make_export(
    settings: Value,
    rules: &Rules,
    ui: Value,
    key: &str,
    gh_token: &str,
    include_secrets: bool,
) -> Value {
    let any_secret = !key.is_empty() || !gh_token.is_empty();
    let mut bundle = json!({"format":FORMAT,"schemaVersion":1,"appVersion":config::APP_VERSION,"exportedAt":chrono::Utc::now().to_rfc3339(),"settings":settings,"pdfRules":rules,"uiPreferences":ui,"secretsIncluded":include_secrets && any_secret});
    if include_secrets && any_secret {
        let mut sec = serde_json::Map::new();
        if !key.is_empty() {
            sec.insert("geminiApiKey".into(), json!(key));
        }
        if !gh_token.is_empty() {
            sec.insert("feedbackGithubToken".into(), json!(gh_token));
        }
        bundle["secrets"] = Value::Object(sec);
    }
    fn omit(value: &mut Value, secret: &str) {
        match value {
            Value::String(text) => *text = text.replace(secret, "[API_KEY_OMITTED]"),
            Value::Object(object) => {
                for value in object.values_mut() {
                    omit(value, secret);
                }
            }
            Value::Array(array) => {
                for value in array {
                    omit(value, secret);
                }
            }
            _ => {}
        }
    }
    if !include_secrets {
        if !key.is_empty() {
            omit(&mut bundle, key);
        }
        if !gh_token.is_empty() {
            omit(&mut bundle, gh_token);
        }
    }
    bundle
}
pub fn export(body: &Value) -> Result<Value, String> {
    let include = boolean(body, "includeSecrets")?.unwrap_or(false);
    let ui = ui_preferences(&body["uiPreferences"])?;
    let (ini_bytes, rules_bytes) =
        config::snapshot_bundle(&config::config_path(), &pdf_renamer::rules_path())?;
    let raw = std::str::from_utf8(ini_bytes.as_deref().unwrap_or_default())
        .map_err(|_| "config.ini không phải UTF-8.")?;
    let read = |key: &str, default: &str| {
        let value = config::read_value(raw, key);
        if value.is_empty() {
            default.to_owned()
        } else {
            value
        }
    };
    let mut prompts = config::default_quick_prompts();
    for (index, prompt) in prompts.iter_mut().enumerate() {
        prompt.label = read(&format!("Prompt{}Label", index + 1), &prompt.label);
        prompt.prompt = config::unescape_ini_multiline(&read(
            &format!("Prompt{}Text", index + 1),
            &config::escape_ini_multiline(&prompt.prompt),
        ));
    }
    let open_mode = read("OpenMode", "both");
    let open_mode = if ["both", "popup", "monitor2"].contains(&open_mode.as_str()) {
        open_mode
    } else {
        "both".into()
    };
    let rules = match rules_bytes {
        Some(bytes) => Rules::from_value(
            &serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
                .map_err(|_| "Không đọc được rules.")?,
        )?,
        None => Rules::default(),
    };
    let settings = json!({"templateFolder":read("TemplateFolder",config::DEFAULT_TEMPLATE_FOLDER),"templateFile":read("TemplateFile",""),"model":read("GeminiModel",config::DEFAULT_GEMINI_MODEL),"showAutoFill":!["0","false"].contains(&read("ShowAutoFill","1").to_ascii_lowercase().as_str()),"openMode":open_mode,"githubRepo":read("GitHubRepo",config::DEFAULT_GITHUB_REPO),"quickPrompts":prompts,"documentAi":crate::document_ai::from_raw(&read(crate::document_ai::KEY,"")),"recordTemplates":crate::record_templates::from_raw(&read(crate::record_templates::KEY,"")).map_err(|e|e.to_string())?,"rawObservationSources":crate::raw_observations::from_raw(&read(crate::raw_observations::KEY,"")).unwrap_or_default(),"feedbackFolder":read(crate::feedback::KEY_FOLDER,""),"feedbackWebhookUrl":read(crate::feedback::KEY_WEBHOOK,""),"feedbackGithubRepo":read(crate::feedback::KEY_GH_REPO,""),"feedbackGithubGroupBy":read(crate::feedback::KEY_GH_GROUP_BY,"machine"),"feedbackGithubMode":read(crate::feedback::KEY_GH_MODE,"issue")});
    let mut bundle = make_export(
        settings,
        &rules,
        ui,
        &read("GeminiApiKey", ""),
        &read(crate::feedback::KEY_GH_TOKEN, ""),
        include,
    );
    bundle["workspace"]=crate::workspace::from_raw(&read(crate::workspace::KEY,""));
    app_log::event(
        "INFO",
        "config_exported",
        json!({"secretsIncluded":bundle["secretsIncluded"]}),
    );
    Ok(bundle)
}
struct ImportPlan {
    updates: Vec<(String, String)>,
    rules: Rules,
    ui: Value,
    has_secret: bool,
}
fn plan(body: &Value) -> Result<ImportPlan, String> {
    let bundle = &body["config"];
    if serde_json::to_vec(bundle).map_err(|e| e.to_string())?.len() > 1024 * 1024 {
        return Err("File cấu hình quá lớn (tối đa 1 MB).".into());
    }
    if bundle["format"] != FORMAT || bundle["schemaVersion"] != 1 {
        return Err("Không đúng file cấu hình Tentamus Lab Assistant hoặc phiên bản schema chưa được hỗ trợ.".into());
    }
    let settings = bundle["settings"]
        .as_object()
        .ok_or("Thiếu settings trong file cấu hình.")?;
    if let Some(unknown) = settings
        .keys()
        .find(|k| !PORTABLE_FIELDS.contains(&k.as_str()))
    {
        return Err(format!("Trường cấu hình không được nhập: {unknown}"));
    }
    let mut values = updates(&bundle["settings"])?;
    if let Some(preferences)=bundle.get("workspace") {
        values.push((crate::workspace::KEY.into(),crate::workspace::merge(&crate::workspace::defaults(),preferences)?.to_string()));
    }
    if boolean(body, "importPaths")? == Some(false) {
        values.retain(|(key, _)| {
            key != "TemplateFolder"
                && key != "TemplateFile"
                && key != crate::raw_observations::KEY
                && key != crate::feedback::KEY_FOLDER
        });
    }
    let mut has_secret = false;
    let import_secrets = boolean(body, "importSecrets")? == Some(true);
    if let Some(secret) = bundle.get("secrets") {
        if secret
            .as_object()
            .is_none_or(|o| o.keys().any(|k| k != "geminiApiKey" && k != "feedbackGithubToken"))
        {
            return Err("Cấu trúc secrets không hợp lệ.".into());
        }
        if let Some(key) = text(secret, "geminiApiKey", 1024, false)? {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                has_secret = true;
                if import_secrets {
                    values.push(("GeminiApiKey".into(), trimmed.into()));
                }
            }
        }
        if let Some(gh_tok) = text(secret, "feedbackGithubToken", 512, false)? {
            let trimmed = crate::feedback::validate_github_token(gh_tok)?;
            if !trimmed.is_empty() {
                has_secret = true;
                if import_secrets {
                    values.push((crate::feedback::KEY_GH_TOKEN.into(), trimmed));
                }
            }
        }
    }
    Ok(ImportPlan {
        updates: values,
        rules: Rules::from_value(&bundle["pdfRules"])?,
        ui: ui_preferences(&bundle["uiPreferences"])?,
        has_secret,
    })
}
pub fn preview(body: &Value) -> Result<Value, String> {
    let plan = plan(body)?;
    Ok(
        json!({"ok":true,"fieldCount":plan.updates.len(),"provider":plan.rules.ocr_provider,"model":body["config"]["settings"]["model"],"templateFolder":body["config"]["settings"]["templateFolder"],"hasApiKeyInFile":plan.has_secret,"willReplaceApiKey":plan.updates.iter().any(|(k,_)| k == "GeminiApiKey"),"uiPreferences":plan.ui}),
    )
}
fn apply_at(body: &Value, config_path: &Path, rules_path: &Path) -> Result<Value, String> {
    let plan = plan(body)?;
    let bytes = serde_json::to_vec_pretty(&plan.rules).map_err(|e| e.to_string())?;
    config::save_bundle(config_path, &plan.updates, Some((rules_path, &bytes)))?;
    app_log::event(
        "INFO",
        "config_imported",
        json!({"fieldCount":plan.updates.len(),"provider":plan.rules.ocr_provider,"replacedApiKey":plan.updates.iter().any(|(key,_)| key == "GeminiApiKey")}),
    );
    Ok(
        json!({"ok":true,"uiPreferences":plan.ui,"message":"Đã nhập cấu hình và rules; bản cũ được lưu trong file .bak."}),
    )
}
pub fn import(body: &Value) -> Result<Value, String> {
    let result = apply_at(body, &config::config_path(), &pdf_renamer::rules_path())?;
    crate::gemini::clear_model_cache();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bundle(include: bool) -> Value {
        make_export(
            json!({"model":"auto","templateFolder":"D:\\Lab folder","quickPrompts":config::default_quick_prompts()}),
            &Rules::default(),
            json!({"overwrite":false}),
            "TEST-PRIVATE-KEY",
            "TEST-GH-TOKEN",
            include,
        )
    }
    #[test]
    fn portable_bundle_preserves_keys_unless_explicitly_requested_and_validates_before_writing() {
        let without = bundle(false);
        assert!(!without.to_string().contains("TEST-PRIVATE-KEY"));
        assert!(!without.to_string().contains("TEST-GH-TOKEN"));
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("config-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let ini = root.join("config.ini");
        let rules = root.join("rules.json");
        let original=b"[Settings]\r\nGeminiApiKey=KEEP-LOCAL-KEY\r\nFeedbackGitHubToken=KEEP-GH-TOKEN\r\nTemplateFolder=C:\\Old\r\nUnknown=keep\r\n";
        std::fs::write(&ini, original).unwrap();
        std::fs::write(&rules, b"old rules").unwrap();
        let body = json!({"config":bundle(true),"importPaths":false});
        assert_eq!(preview(&body).unwrap()["willReplaceApiKey"], false);
        apply_at(&body, &ini, &rules).unwrap();
        let after = std::fs::read_to_string(&ini).unwrap();
        assert!(after.contains("GeminiApiKey=KEEP-LOCAL-KEY"));
        assert!(after.contains("FeedbackGitHubToken=KEEP-GH-TOKEN"));
        assert!(after.contains("TemplateFolder=C:\\Old"));
        assert!(after.contains("Unknown=keep"));
        assert_eq!(
            std::fs::read(ini.with_extension("ini.bak")).unwrap(),
            original
        );
        let before = std::fs::read(&ini).unwrap();
        let mut invalid = body.clone();
        invalid["config"]["settings"]["model"] = json!("auto\nGeminiApiKey=INJECTED");
        assert!(apply_at(&invalid, &ini, &rules).is_err());
        assert_eq!(std::fs::read(&ini).unwrap(), before);
        let mut explicit = body.clone();
        explicit["importSecrets"] = json!(true);
        apply_at(&explicit, &ini, &rules).unwrap();
        let final_ini = std::fs::read_to_string(&ini).unwrap();
        assert!(final_ini.contains("GeminiApiKey=TEST-PRIVATE-KEY"));
        assert!(final_ini.contains("FeedbackGitHubToken=TEST-GH-TOKEN"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn locked_rules_roll_back_the_ini_instead_of_reporting_success() {
        use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("config-lock-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let ini = root.join("config.ini");
        let rules = root.join("rules.json");
        let before = b"[Settings]\r\nGeminiApiKey=KEEP\r\n";
        std::fs::write(&ini, before).unwrap();
        std::fs::write(&rules, b"old rules").unwrap();
        let handle = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&rules)
            .unwrap();
        assert!(apply_at(&json!({"config":bundle(false)}), &ini, &rules).is_err());
        assert_eq!(std::fs::read(&ini).unwrap(), before);
        assert_eq!(std::fs::read(&rules).unwrap(), b"old rules");
        drop(handle);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn general_settings_only_patch_ocr_and_keep_custom_naming_rules() {
        let mut custom = json!(Rules::default());
        custom["company_aliases"]["SYNTHETIC CUSTOMER"] = json!("CUSTOM");
        custom["templates"]["standard"] = json!("CUSTOM_{document_no}_{company}");
        let next = merge_ocr_patch(
            Some(&serde_json::to_vec(&custom).unwrap()),
            &json!({"ocr_provider":"auto","gemini_timeout_secs":20}),
        )
        .unwrap();
        let changed: Value = serde_json::from_slice(&next).unwrap();
        assert_eq!(changed["company_aliases"], custom["company_aliases"]);
        assert_eq!(changed["templates"], custom["templates"]);
        assert_eq!(changed["ocr_provider"], "auto");
        assert!(merge_ocr_patch(None, &json!({"gemini_timeout_secs":0})).is_err());
    }
}
