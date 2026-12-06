//! Declarative, portable record templates. No scripts or executable expressions.
use anyhow::{ensure, Context, Result};
use calamine::{Data, Range};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
pub const KEY: &str = "RecordTemplateSettings";
pub const CODE_PATTERN: &str = r"(?i)\b(?:\d{2}-\d{5,7}|IRM\d{4}-\d{2})\b";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub schema_version: u32,
    pub templates: Vec<Template>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub prompt: String,
    pub code_pattern: String,
    pub uppercase_codes: bool,
    pub filename_template: String,
    pub codes_separator: String,
    pub elements_separator: String,
    pub require_elements: bool,
    pub elements: Vec<String>,
    pub excel: Option<Excel>,
    pub pdf: Option<Pdf>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Excel {
    pub sheets: Vec<String>,
    pub code_ranges: Vec<String>,
    pub print_area: String,
    pub last_row: Option<LastRow>,
    pub result_labels: String,
    pub result_columns: Vec<String>,
    #[serde(default)]
    pub result_rows: Vec<u32>,
    #[serde(default)]
    pub result_pattern: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LastRow {
    pub column: String,
    pub first: u32,
    pub last: u32,
    pub stop_at_blank: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pdf {
    #[serde(default = "pdf_source")]
    pub source: String,
    pub contains_any: Vec<String>,
    pub result_pattern: String,
    pub require_number: bool,
}
fn pdf_source() -> String {
    "table".into()
}
pub fn defaults() -> Settings {
    serde_json::from_str(include_str!("../assets/record_templates.default.json"))
        .expect("valid built-in templates")
}
pub fn regex(pattern: &str) -> Result<Regex> {
    ensure!(
        !pattern.is_empty() && pattern.len() <= 2048,
        "Regex phải có từ 1 đến 2.048 byte"
    );
    RegexBuilder::new(pattern)
        .size_limit(1024 * 1024)
        .dfa_size_limit(1024 * 1024)
        .build()
        .map_err(Into::into)
}
pub fn column(s: &str) -> Result<u32> {
    ensure!(
        !s.is_empty() && s.len() <= 3 && s.bytes().all(|c| c.is_ascii_uppercase()),
        "Cột phải là chữ Excel, ví dụ A, H, AA"
    );
    let c = s.bytes().fold(0u32, |n, c| n * 26 + (c - b'A' + 1) as u32);
    ensure!(c <= 200, "Cột vượt giới hạn 200 cột");
    Ok(c)
}
fn point(s: &str) -> Result<(u32, u32)> {
    let i = s
        .find(|c: char| c.is_ascii_digit())
        .context("Thiếu số dòng")?;
    Ok((s[i..].parse::<u32>()?, column(&s[..i])?))
}
fn rectangle(value: &str) -> Result<(u32, u32, u32, u32)> {
    let normalized = crate::workbook_layout::normalize(value, "")?;
    ensure!(
        !normalized.contains(','),
        "Mỗi vùng đọc phải là một hình chữ nhật"
    );
    let mut parts = normalized.split(':');
    let a = point(parts.next().unwrap())?;
    let b = point(parts.next().unwrap())?;
    ensure!(
        (b.0 - a.0 + 1) as u64 * (b.1 - a.1 + 1) as u64 <= 60000,
        "Một vùng đọc vượt 60.000 ô"
    );
    Ok((a.0, a.1, b.0, b.1))
}
fn checked_text(value: &str, max: usize) -> Result<()> {
    ensure!(
        !value.trim().is_empty() && value.len() <= max && !value.contains(['\0', '\r', '\n']),
        "Nội dung rỗng, quá dài hoặc có ký tự xuống dòng/NUL"
    );
    Ok(())
}
pub fn validate(value: &Value) -> Result<Settings> {
    ensure!(
        serde_json::to_vec(value)?.len() <= 256 * 1024,
        "Config mẫu vượt 256 KB"
    );
    let s: Settings = serde_json::from_value(value.clone())?;
    ensure!(
        s.schema_version == 1 && s.templates.len() <= 64,
        "Schema phải là 1, tối đa 64 mẫu"
    );
    let mut ids = std::collections::HashSet::new();
    for t in &s.templates {
        ensure!(
            !t.id.is_empty()
                && t.id.len() <= 64
                && t.id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                && ids.insert(&t.id),
            "ID mẫu bị trùng hoặc không hợp lệ"
        );
        checked_text(&t.name, 160)?;
        ensure!(
            t.prompt.len() <= 16000 && !t.prompt.contains('\0'),
            "Prompt của mẫu tối đa 16.000 byte, không chứa NUL"
        );
        ensure!(
            regex(&t.code_pattern)?.captures_len() <= 2,
            "Regex mã mẫu chỉ dùng tối đa một nhóm bắt (dùng (?:...) cho nhóm phụ)"
        );
        checked_text(&t.filename_template, 240)?;
        let literal = t
            .filename_template
            .replace("{codes}", "CODE")
            .replace("{elements}", "ELEMENT");
        ensure!(
            t.filename_template.contains("{codes}") && !literal.contains(['{', '}']),
            "Mẫu tên cần {{codes}}; chỉ hỗ trợ {{codes}} và {{elements}}"
        );
        crate::testing_records::valid_name(&literal)?;
        ensure!(
            t.codes_separator.len() <= 10
                && t.elements_separator.len() <= 10
                && !t
                    .codes_separator
                    .chars()
                    .chain(t.elements_separator.chars())
                    .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)),
            "Dấu phân cách tên không hợp lệ"
        );
        ensure!(t.elements.len() <= 128, "Tối đa 128 chỉ tiêu");
        let mut elems = std::collections::HashSet::new();
        for e in &t.elements {
            checked_text(e, 80)?;
            ensure!(
                !e.contains(['{', '}', '\\', '/', ':', '*', '?', '"', '<', '>', '|'])
                    && elems.insert(e),
                "Chỉ tiêu trùng hoặc có ký tự tên file không hợp lệ"
            );
        }
        ensure!(
            !t.require_elements
                || (!t.elements.is_empty() && t.filename_template.contains("{elements}")),
            "Mẫu bắt buộc chỉ tiêu cần danh sách chỉ tiêu và {{elements}} trong tên"
        );
        ensure!(
            t.excel.is_some() || t.pdf.is_some(),
            "Mẫu cần quy tắc Excel hoặc PDF"
        );
        if let Some(x) = &t.excel {
            ensure!(
                !x.sheets.is_empty()
                    && x.sheets.len() <= 32
                    && !x.code_ranges.is_empty()
                    && x.code_ranges.len() <= 16
                    && x.result_columns.len() <= 32,
                "Cần sheet và vùng mã mẫu; quá nhiều vùng/cột"
            );
            for name in &x.sheets {
                checked_text(name, 124)?;
            }
            if let Some(l) = &x.last_row {
                column(&l.column)?;
                ensure!(
                    l.first > 0 && l.first <= l.last && l.last <= 30000,
                    "Dòng cuối phải trong 1–30.000"
                );
            }
            let max_row = x
                .last_row
                .as_ref()
                .map(|l| l.last)
                .unwrap_or(30000)
                .to_string();
            for area in &x.code_ranges {
                checked_text(area, 512)?;
                ensure!(
                    !area.contains("{last_row}") || x.last_row.is_some(),
                    "{{last_row}} cần cấu hình lastRow"
                );
                rectangle(&area.replace("{last_row}", &max_row))?;
            }
            if !x.print_area.is_empty() {
                checked_text(&x.print_area, 512)?;
                ensure!(
                    !x.print_area.contains("{last_row}") || x.last_row.is_some(),
                    "{{last_row}} cần cấu hình lastRow"
                );
                crate::workbook_layout::normalize(
                    &x.print_area.replace("{last_row}", &max_row),
                    "",
                )?;
            }
            if !x.result_labels.is_empty() {
                let (a, b, c, d) = rectangle(&x.result_labels)?;
                ensure!((b==d&&!x.result_columns.is_empty())||(a==c&&!x.result_rows.is_empty()),"Vùng nhãn chỉ tiêu cần một cột kèm cột kết quả, hoặc một dòng kèm dòng kết quả");
            }
            for c in &x.result_columns {
                column(c)?;
            }
            ensure!(
                x.result_rows.len() <= 256 && x.result_rows.iter().all(|r| *r > 0 && *r <= 30000),
                "Dòng kết quả vượt giới hạn"
            );
            if !x.result_pattern.is_empty() {
                regex(&x.result_pattern)?;
            }
        }
        if let Some(p) = &t.pdf {
            ensure!(
                ["table", "text", "both"].contains(&p.source.as_str()),
                "Nguồn đọc PDF phải là table, text hoặc both"
            );
            ensure!(
                p.contains_any.len() <= 16,
                "Tối đa 16 dấu hiệu nhận diện PDF"
            );
            for marker in &p.contains_any {
                checked_text(marker, 200)?;
            }
            ensure!(
                !p.contains_any.is_empty() || !p.result_pattern.is_empty(),
                "PDF cần dấu hiệu nhận diện hoặc regex kết quả"
            );
            if !p.result_pattern.is_empty() {
                ensure!(
                    regex(&p.result_pattern)?.captures_len() == 3,
                    "Regex PDF cần hai nhóm: (chỉ tiêu)(phần kết quả)"
                );
            }
        }
    }
    Ok(s)
}
pub fn from_raw(raw: &str) -> Result<Settings> {
    if raw.trim().is_empty() {
        Ok(defaults())
    } else {
        validate(&serde_json::from_str::<Value>(raw)?)
    }
}
pub fn load() -> Result<Settings> {
    from_raw(&crate::config::read_ini(KEY))
}
fn revision(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}
pub fn get() -> Value {
    let raw = crate::config::read_ini(KEY);
    let common = json!({"revision":revision(&raw),"defaults":defaults(),"configPath":crate::config::config_path()});
    let mut v = common;
    match from_raw(&raw) {
        Ok(s) => {
            v["ok"] = json!(true);
            v["settings"] = json!(s);
        }
        Err(e) => {
            v["ok"] = json!(false);
            v["error"] = json!(format!("Config mẫu lỗi: {e}"));
        }
    }
    v
}
pub fn save(body: &Value) -> Result<Value, String> {
    let settings = validate(&body["settings"]).map_err(|e| e.to_string())?;
    let expected = body["revision"]
        .as_str()
        .ok_or("Thiếu revision; tải lại config trước khi lưu")?;
    let raw = crate::config::patch_ini_value(KEY, |current| {
        if revision(current) != expected {
            return Err("Config đã đổi ở cửa sổ khác. Tải lại trước khi lưu.".into());
        }
        serde_json::to_string(&settings).map_err(|e| e.to_string())
    })?;
    Ok(json!({"ok":true,"settings":settings,"revision":revision(&raw)}))
}
pub fn extract_codes(text: &str, pattern: &str, uppercase: bool) -> Result<Vec<String>> {
    let re = regex(pattern)?;
    let mut out = vec![];
    for cap in re.captures_iter(text) {
        let value = cap.get(1).or_else(|| cap.get(0)).unwrap().as_str();
        let value = if uppercase {
            value.to_uppercase()
        } else {
            value.to_owned()
        };
        if !out.contains(&value) {
            out.push(value);
        }
        ensure!(out.len() <= 1000, "Hồ sơ vượt 1.000 mã mẫu");
    }
    Ok(out)
}
fn cell(data: &Range<Data>, r: u32, c: u32) -> String {
    data.get_value((r - 1, c - 1))
        .map(ToString::to_string)
        .unwrap_or_default()
}
fn number(s: &str) -> bool {
    s.split_whitespace().any(|v| {
        v.trim_start_matches(['<', '>'])
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(|v| v.is_finite())
    })
}
pub struct Plan {
    pub codes: Vec<String>,
    pub elements: Vec<String>,
    pub range: String,
    pub name: String,
    pub warning: String,
    pub template: Template,
}
pub fn filename(t: &Template, codes: &[String], elements: &[String]) -> Result<String> {
    ensure!(
        !codes.is_empty(),
        "Chưa nhận diện được mã mẫu theo mẫu {}",
        t.name
    );
    ensure!(
        !t.require_elements || !elements.is_empty(),
        "Chưa xác định được chỉ tiêu có kết quả theo mẫu {}",
        t.name
    );
    let s = t
        .filename_template
        .replace("{codes}", &codes.join(&t.codes_separator))
        .replace("{elements}", &elements.join(&t.elements_separator));
    crate::testing_records::valid_name(&s)?;
    Ok(s)
}
fn plan(t: &Template, codes: Vec<String>, elements: Vec<String>, range: String) -> Plan {
    let name = filename(t, &codes, &elements);
    Plan {
        codes,
        elements,
        range,
        name: name.as_ref().cloned().unwrap_or_default(),
        warning: name.err().map(|e| e.to_string()).unwrap_or_default(),
        template: t.clone(),
    }
}
pub fn excel(t: &Template, data: &Range<Data>) -> Result<Plan> {
    let x = t.excel.as_ref().context("Mẫu không có cấu hình Excel")?;
    let last = if let Some(l) = &x.last_row {
        let c = column(&l.column)?;
        let mut last = l.first - 1;
        for r in l.first..=l.last {
            if cell(data, r, c).trim().is_empty() {
                if l.stop_at_blank {
                    break;
                }
            } else {
                last = r;
            }
        }
        Some(last)
    } else {
        None
    };
    let expand = |s: &str| s.replace("{last_row}", &last.unwrap_or(0).to_string());
    let mut text = String::new();
    for area in &x.code_ranges {
        if area.contains("{last_row}")
            && last.is_some_and(|v| v < x.last_row.as_ref().unwrap().first)
        {
            continue;
        }
        let (r, c, er, ec) = rectangle(&expand(area))?;
        for row in r..=er {
            for col in c..=ec {
                text.push_str(&cell(data, row, col));
                text.push(' ');
            }
        }
    }
    let codes = extract_codes(&text, &t.code_pattern, t.uppercase_codes)?;
    let mut labels = vec![];
    let result_re = if x.result_pattern.is_empty() {
        None
    } else {
        Some(regex(&x.result_pattern)?)
    };
    let result_at = |row: u32, col: u32| {
        let value = cell(data, row, col);
        if let Some(re) = &result_re {
            re.is_match(&value)
        } else {
            matches!(
                data.get_value((row - 1, col - 1)),
                Some(Data::Float(_) | Data::Int(_))
            ) || number(&value)
        }
    };
    if !x.result_labels.is_empty() {
        let (r, c, er, ec) = rectangle(&x.result_labels)?;
        if c == ec && !x.result_columns.is_empty() {
            for row in r..=er {
                if x.result_columns
                    .iter()
                    .any(|col| column(col).is_ok_and(|col| result_at(row, col)))
                {
                    labels.push(cell(data, row, c));
                }
            }
        } else {
            for col in c..=ec {
                if x.result_rows.iter().any(|row| result_at(*row, col)) {
                    labels.push(cell(data, r, col));
                }
            }
        }
    }

    let elements = t
        .elements
        .iter()
        .filter(|e| {
            labels
                .iter()
                .any(|s| s.trim().eq_ignore_ascii_case(e.trim()))
        })
        .cloned()
        .collect();
    let range = if x.print_area.contains("{last_row}")
        && last.is_some_and(|v| v < x.last_row.as_ref().unwrap().first)
    {
        String::new()
    } else {
        expand(&x.print_area)
    };
    Ok(plan(t, codes, elements, range))
}
pub fn pdf(s: &Settings, text: &str, lines: &str) -> Result<Option<Plan>> {
    for t in s.templates.iter().filter(|t| t.enabled) {
        let Some(p) = &t.pdf else { continue };
        let markers = p.contains_any.is_empty()
            || p.contains_any
                .iter()
                .any(|m| text.to_uppercase().contains(&m.to_uppercase()));
        if !markers {
            continue;
        }
        let mut labels = vec![];
        if !p.result_pattern.is_empty() {
            let re = regex(&p.result_pattern)?;
            let sources = match p.source.as_str() {
                "text" => vec![text],
                "both" => vec![lines, text],
                _ => vec![lines],
            };
            for line in sources.iter().flat_map(|text| text.lines()) {
                if let Some(cap) = re.captures(line) {
                    if !p.require_number || number(&cap[2]) {
                        labels.push(cap[1].to_owned());
                    }
                }
            }
        }
        let elements = t
            .elements
            .iter()
            .filter(|e| labels.iter().any(|s| s == *e))
            .cloned()
            .collect::<Vec<_>>();
        if p.contains_any.is_empty() && elements.is_empty() {
            continue;
        }
        let codes = extract_codes(text, &t.code_pattern, t.uppercase_codes)?;
        return Ok(Some(plan(t, codes, elements, String::new())));
    }
    Ok(None)
}
pub fn metadata(plan: &Plan) -> Value {
    json!({"name":plan.name,"codes":plan.codes,"elements":plan.elements,"range":plan.range,"warning":plan.warning,"templateId":plan.template.id,"templateName":plan.template.name,"templateReady":!plan.name.is_empty(),"filenameTemplate":plan.template.filename_template,"codePattern":plan.template.code_pattern,"uppercaseCodes":plan.template.uppercase_codes,"templatePrompt":plan.template.prompt,"kind":match plan.template.id.as_str(){"fat"=>"fat","metals"=>"metals",_=>"custom"}})
}
#[cfg(test)]
mod tests {
    use super::*;
    pub fn custom() -> Template {
        let mut t = defaults().templates[1].clone();
        t.id = "micro".into();
        t.name = "Vi sinh mẫu mới".into();
        t.code_pattern = r"(LAB-\d{3})".into();
        t.filename_template = "{codes}_{elements}_MICRO.pdf".into();
        t.elements = vec!["TPC".into(), "Yeast".into()];
        t.excel = Some(Excel {
            sheets: vec!["Bio".into()],
            code_ranges: vec!["A4:A5".into()],
            print_area: "A1:D6".into(),
            last_row: None,
            result_labels: "B2:C2".into(),
            result_columns: vec![],
            result_rows: vec![3],
            result_pattern: "(?i)^(positive|negative)$".into(),
        });
        t.pdf = Some(Pdf {
            source: "text".into(),
            contains_any: vec!["MICRO TEST".into()],
            result_pattern: r"(\w+)\s+(POSITIVE|NEGATIVE)".into(),
            require_number: false,
        });
        t
    }
    #[test]
    fn default_templates_and_new_row_layout_qualitative_rules_work_without_code_changes() {
        validate(&json!(defaults())).unwrap();
        let t = custom();
        let settings = validate(&json!({"schemaVersion":1,"templates":[t]})).unwrap();
        let t = &settings.templates[0];
        let mut data = Range::new((0, 0), (5, 3));
        for (pos, text) in [
            ((1, 1), "TPC"),
            ((1, 2), "Yeast"),
            ((2, 1), "Positive"),
            ((3, 0), "LAB-001"),
            ((4, 0), "LAB-002"),
        ] {
            data.set_value(pos, Data::String(text.into()));
        }
        let p = excel(t, &data).unwrap();
        assert_eq!(p.name, "LAB-001 LAB-002_TPC_MICRO.pdf");
        assert_eq!(p.range, "A1:D6");
        let p = pdf(
            &settings,
            "MICRO TEST LAB-001\nTPC POSITIVE",
            "TPC POSITIVE",
        )
        .unwrap()
        .unwrap();
        assert_eq!(p.name, "LAB-001_TPC_MICRO.pdf");
        let roundtrip = from_raw(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(json!(roundtrip), json!(settings));
    }
    #[test]
    fn configs_reject_unknown_execution_keys_bad_ranges_regex_and_duplicates() {
        let valid = json!(Settings {
            schema_version: 1,
            templates: vec![custom()]
        });
        for (path, value) in [
            ("filenameTemplate", json!("../{codes}.pdf")),
            ("filenameTemplate", json!("{codes}_{unknown}.pdf")),
            ("codePattern", json!("(?=unsafe)")),
            ("execute", json!("cmd.exe")),
            ("id", json!("../outside")),
        ] {
            let mut s = valid.clone();
            s["templates"][0][path] = value;
            assert!(validate(&s).is_err(), "{path}");
        }
        let mut s = valid.clone();
        s["templates"][0]["excel"]["codeRanges"] = json!(["A1:XFD99999"]);
        assert!(validate(&s).is_err());
        let mut s = valid.clone();
        s["templates"][0]["excel"]["printArea"] = json!("A1:B{last_row}");
        assert!(validate(&s).is_err());
        let mut s = valid.clone();
        s["templates"].as_array_mut().unwrap().push(json!(custom()));
        assert!(validate(&s).is_err());
        let mut s = valid.clone();
        s["schemaVersion"] = json!(2);
        assert!(validate(&s).is_err());
        assert!(from_raw("broken JSON").is_err());
        assert_eq!(from_raw("").unwrap().templates.len(), 2);
    }
}
