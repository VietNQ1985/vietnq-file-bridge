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
    #[serde(default = "default_code_pattern")]
    pub code_pattern: String,
    #[serde(default = "default_true")]
    pub uppercase_codes: bool,
    pub filename_template: String,
    #[serde(default = "default_space")]
    pub codes_separator: String,
    #[serde(default = "default_space")]
    pub elements_separator: String,
    #[serde(default)]
    pub require_elements: bool,
    #[serde(default)]
    pub elements: Vec<String>,
    pub excel: Option<Excel>,
    pub pdf: Option<Pdf>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtractedFields {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub analyte: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub form_code: String,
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
    #[serde(default)]
    pub contains_any: Vec<String>,
    #[serde(default)]
    pub result_pattern: String,
    #[serde(default)]
    pub require_number: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub extract_fields: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_mode: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_analyte: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_unit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_method: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub method_colon_replacement: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date_format: String,
}
fn pdf_source() -> String {
    "table".into()
}
fn default_code_pattern() -> String {
    CODE_PATTERN.into()
}
fn default_true() -> bool {
    true
}
fn default_space() -> String {
    " ".into()
}
fn is_false(v: &bool) -> bool {
    !*v
}
impl Default for Pdf {
    fn default() -> Self {
        Self {
            source: pdf_source(),
            contains_any: Vec::new(),
            result_pattern: String::new(),
            require_number: false,
            extract_fields: false,
            default_mode: String::new(),
            default_analyte: String::new(),
            default_unit: String::new(),
            default_method: String::new(),
            method_colon_replacement: String::new(),
            date_format: String::new(),
        }
    }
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
            .replace("{elements}", "ELEMENT")
            .replace("{mode}", "DL")
            .replace("{analyte}", "Coliforms")
            .replace("{unit}", "MPN")
            .replace("{method}", "ISO 4831-2006")
            .replace("{date}", "01122026")
            .replace("{form_code}", "TM-MB-01.11-F02");
        let has_token = [
            "{codes}",
            "{elements}",
            "{mode}",
            "{analyte}",
            "{unit}",
            "{method}",
            "{date}",
            "{form_code}",
        ]
        .iter()
        .any(|tok| t.filename_template.contains(tok));
        ensure!(
            has_token && !literal.contains(['{', '}']),
            "Mẫu tên cần ít nhất một biến hợp lệ ({{codes}}, {{elements}}, {{mode}}, {{analyte}}, {{unit}}, {{method}}, {{date}}, {{form_code}})"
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
                p.contains_any.len() <= 24,
                "Tối đa 24 dấu hiệu nhận diện PDF"
            );
            for marker in &p.contains_any {
                checked_text(marker, 200)?;
            }
            ensure!(
                !p.contains_any.is_empty() || !p.result_pattern.is_empty() || p.extract_fields,
                "PDF cần dấu hiệu nhận diện, regex kết quả hoặc bật trích xuất trường"
            );
            if !p.result_pattern.is_empty() {
                ensure!(
                    regex(&p.result_pattern)?.captures_len() == 3,
                    "Regex PDF cần hai nhóm: (chỉ tiêu)(phần kết quả)"
                );
            }
            if !p.default_mode.trim().is_empty() {
                let m = normalize_mode(&p.default_mode);
                ensure!(
                    m == "DL" || m == "DT",
                    "Loại mặc định phải là DL hoặc DT"
                );
            }
            for opt in [&p.default_analyte, &p.default_unit, &p.default_method] {
                if !opt.trim().is_empty() {
                    checked_text(opt, 120)?;
                    ensure!(
                        !opt.chars().any(|c| c.is_control() || "\\*?\"<>|".contains(c)),
                        "Giá trị mặc định chứa ký tự tên file không hợp lệ"
                    );
                }
            }
            if !p.default_analyte.trim().is_empty() || !p.default_unit.trim().is_empty() {
                for opt in [&p.default_analyte, &p.default_unit] {
                    ensure!(
                        !opt.chars().any(|c| "/:".contains(c)),
                        "Chỉ tiêu / ĐVT mặc định không được chứa / hoặc :"
                    );
                }
            }
            ensure!(
                p.method_colon_replacement.len() <= 4
                    && !p
                        .method_colon_replacement
                        .chars()
                        .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)),
                "Ký tự thay dấu ':' trong phương pháp không hợp lệ"
            );
            ensure!(
                p.date_format.is_empty()
                    || ["ddMMyyyy", "yyyyMMdd", "dd-MM-yyyy", "dd.MM.yyyy"]
                        .contains(&p.date_format.as_str()),
                "Định dạng ngày hỗ trợ: ddMMyyyy, yyyyMMdd, dd-MM-yyyy, dd.MM.yyyy"
            );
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
    pub fields: ExtractedFields,
    pub range: String,
    pub name: String,
    pub warning: String,
    pub template: Template,
}
pub fn fold_vi_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        let mapped = match ch {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ'
            | 'ẩ' | 'ẫ' | 'ậ' | 'À' | 'Á' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ẳ' | 'Ẵ'
            | 'Ặ' | 'Â' | 'Ầ' | 'Ấ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'a',
            'đ' | 'Đ' => 'd',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' | 'È' | 'É' | 'Ẻ'
            | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ề' | 'Ế' | 'Ể' | 'Ễ' | 'Ệ' => 'e',
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' | 'Ì' | 'Í' | 'Ỉ' | 'Ĩ' | 'Ị' => 'i',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
            | 'ở' | 'ỡ' | 'ợ' | 'Ò' | 'Ó' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ồ' | 'Ố' | 'Ổ' | 'Ỗ'
            | 'Ộ' | 'Ơ' | 'Ờ' | 'Ớ' | 'Ở' | 'Ỡ' | 'Ợ' => 'o',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' | 'Ù' | 'Ú' | 'Ủ'
            | 'Ũ' | 'Ụ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ử' | 'Ữ' | 'Ự' => 'u',
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ỳ' | 'Ý' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'y',
            other => other.to_ascii_lowercase(),
        };
        if mapped.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}
pub fn sanitize_filename_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.trim().chars() {
        if ch.is_control() || "\\*?\"<>|".contains(ch) {
            continue;
        }
        let mapped = match ch {
            ':' | '/' => '-',
            c if c.is_whitespace() => ' ',
            other => other,
        };
        if mapped == ' ' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim_matches(|c: char| c == ' ' || c == '-' || c == '_')
        .to_owned()
}
pub fn normalize_mode(raw: &str) -> String {
    let f = fold_vi_ascii(raw);
    if f.is_empty() {
        return String::new();
    }
    if f.contains("dinh luong")
        || f.contains("enumeration")
        || f.contains("quantitative")
        || Regex::new(r"\bdl\b").unwrap().is_match(&f)
    {
        return "DL".into();
    }
    if f.contains("dinh tinh")
        || f.contains("phat hien")
        || f.contains("qualitative")
        || f.contains("detection")
        || Regex::new(r"\bdt\b").unwrap().is_match(&f)
    {
        return "DT".into();
    }
    String::new()
}
pub fn normalize_unit(raw: &str) -> String {
    let re = Regex::new(r"(?i)\b(MPN|CFU|MNP)\b").unwrap();
    if let Some(m) = re.find(raw) {
        let u = m.as_str().to_ascii_uppercase();
        if u == "MNP" { "MPN".into() } else { u }
    } else {
        String::new()
    }
}
pub fn normalize_analyte(raw: &str) -> String {
    let f = fold_vi_ascii(raw);
    if f.is_empty() {
        return String::new();
    }
    let has_coliform = f.contains("coliform") || f.contains("colifom");
    if (f.contains("fecal")
        || f.contains("faecal")
        || f.contains("chiu nhiet")
        || f.contains("thermotolerant"))
        && has_coliform
    {
        return "Fecal Coliforms".into();
    }
    if has_coliform {
        return "Coliforms".into();
    }
    if f.contains("e.coli")
        || f.contains("e. coli")
        || f.contains("e coli")
        || f.contains("escherichia coli")
        || f.contains("ecoli")
    {
        return "E.coli".into();
    }
    if f.contains("enterobacteriaceae") {
        return "Enterobacteriaceae".into();
    }
    if f.contains("tpc")
        || f.contains("apc")
        || f.contains("tvsvhk")
        || f.contains("vi sinh vat hieu khi")
        || f.contains("vi khuan hieu khi")
        || f.contains("aerobic plate count")
        || f.contains("total plate count")
    {
        return "TPC".into();
    }
    if f.contains("salmonella") {
        return "Salmonella".into();
    }
    if f.contains("s.aureus")
        || f.contains("s. aureus")
        || f.contains("s aureus")
        || f.contains("staphylococcus aureus")
        || f.contains("coagulase-positive staphylococci")
        || f.contains("tu cau vang")
    {
        return "S.aureus".into();
    }
    if f.contains("bacillus cereus") || f.contains("b.cereus") || f.contains("b. cereus") {
        return "Bacillus cereus".into();
    }
    if f.contains("listeria monocytogenes")
        || f.contains("l.monocytogenes")
        || f.contains("l. monocytogenes")
    {
        return "Listeria monocytogenes".into();
    }
    if f.contains("vibrio parahaemolyticus")
        || f.contains("v.parahaemolyticus")
        || f.contains("v. parahaemolyticus")
    {
        return "Vibrio parahaemolyticus".into();
    }
    if f.contains("vibrio cholerae") || f.contains("v.cholerae") || f.contains("v. cholerae") {
        return "Vibrio cholerae".into();
    }
    if f.contains("clostridium perfringens")
        || f.contains("c.perfringens")
        || f.contains("c. perfringens")
    {
        return "Clostridium perfringens".into();
    }
    if f.contains("clostridium botulinum") || f.contains("c.botulinum") {
        return "Clostridium botulinum".into();
    }
    if f.contains("sulfite-reducing") || f.contains("clostridia khu sulfite") {
        return "Sulfite-Reducing Clostridia".into();
    }
    if f.contains("pseudomonas aeruginosa")
        || f.contains("p.aeruginosa")
        || f.contains("p. aeruginosa")
    {
        return "Pseudomonas aeruginosa".into();
    }
    if f.contains("shigella") {
        return "Shigella".into();
    }
    if f.contains("campylobacter") {
        return "Campylobacter".into();
    }
    if f.contains("cronobacter") {
        return "Cronobacter".into();
    }
    if f.contains("lactic acid bacteria") || f.contains("vi khuan lactic") {
        return "Lactic Acid Bacteria".into();
    }
    if f.contains("yeast")
        || f.contains("mold")
        || f.contains("mould")
        || f.contains("nam men")
        || f.contains("nam moc")
    {
        return "Yeast-Mold".into();
    }
    // Strip common test-method prefixes/units for unrecognized analytes.
    let stripped = Regex::new(
        r"(?i)^\s*(?:định lượng|dinh luong|định tính|dinh tinh|phát hiện|phat hien|xác định|xac dinh|enumeration of|detection of)\s+",
    )
    .unwrap()
    .replace(raw.trim(), "");
    let without_unit = Regex::new(r"(?i)\(\s*(?:MPN|CFU(?:/[gmL]+)?)\s*\)")
        .unwrap()
        .replace_all(&stripped, "");
    sanitize_filename_segment(&without_unit)
}
pub fn normalize_method(raw: &str, colon_rep: &str) -> String {
    let rep = if colon_rep.is_empty() { "-" } else { colon_rep };
    let compact_colon = Regex::new(r"\s*:\s*").unwrap().replace_all(raw.trim(), ":");
    let compact_slash = Regex::new(r"\s*/\s*").unwrap().replace_all(&compact_colon, "/");
    let fda_bam = Regex::new(r"(?i)\bFDA\s*[/\\|.\-\s]*BAM\b")
        .unwrap()
        .replace_all(&compact_slash, "FDA-BAM");
    let replaced = fda_bam.replace(':', rep).replace('/', "-");
    sanitize_filename_segment(&replaced)
}
pub fn normalize_date(raw: &str, date_format: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let sep_re = Regex::new(r"\b(\d{1,2})\s*[/.\-|]\s*(\d{1,2})\s*[/.\-|]\s*(\d{2,4})\b").unwrap();
    let parsed = if let Some(cap) = sep_re.captures(trimmed) {
        let d = cap[1].parse::<u32>().unwrap_or(0);
        let m = cap[2].parse::<u32>().unwrap_or(0);
        let mut y = cap[3].parse::<u32>().unwrap_or(0);
        if y < 100 {
            y += 2000;
        }
        Some((d, m, y))
    } else {
        let compact_re = Regex::new(r"\b(\d{2})(\d{2})(20\d{2})\b").unwrap();
        compact_re.captures(trimmed).map(|cap| {
            (
                cap[1].parse::<u32>().unwrap_or(0),
                cap[2].parse::<u32>().unwrap_or(0),
                cap[3].parse::<u32>().unwrap_or(0),
            )
        })
    };
    let Some((d, m, y)) = parsed else {
        return String::new();
    };
    if !(2000..=2099).contains(&y) || chrono::NaiveDate::from_ymd_opt(y as i32, m, d).is_none() {
        return String::new();
    }
    match date_format {
        "yyyyMMdd" => format!("{y:04}{m:02}{d:02}"),
        "dd-MM-yyyy" => format!("{d:02}-{m:02}-{y:04}"),
        "dd.MM.yyyy" => format!("{d:02}.{m:02}.{y:04}"),
        _ => format!("{d:02}{m:02}{y:04}"),
    }
}
fn is_ignored_date_line(folded_line: &str) -> bool {
    [
        "nguoi tham tra",
        "tham tra",
        "doc ket qua",
        "ngay doc",
        "ban hanh",
        "sua doi",
        "hieu luc",
        "kiem tra",
        "phe duyet",
        "xem xet",
        "review",
        "approve",
        "issue",
    ]
    .iter()
    .any(|kw| folded_line.contains(kw))
}
pub fn extract_pdf_fields(text: &str, pdf_cfg: &Pdf) -> ExtractedFields {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let header_lines = &lines[..lines.len().min(25)];
    let top_lines = &lines[..lines.len().min(15)];
    let header_joined = header_lines.join("\n");

    let form_re = Regex::new(r"(?i)\b(TM/[A-Z]{2,5}/\d{2}\.\d{2,3}/F\d{2})\b").unwrap();
    let form_code = form_re
        .find(&header_joined)
        .map(|m| sanitize_filename_segment(m.as_str()))
        .unwrap_or_default();

    let mut mode = String::new();
    let mut analyte = String::new();
    let mut unit = String::new();

    for line in header_lines {
        let f = fold_vi_ascii(line);
        let is_title = f.contains("dinh luong")
            || f.contains("dinh tinh")
            || f.contains("phat hien")
            || f.contains("enumeration")
            || f.contains("detection");
        if is_title {
            if mode.is_empty() {
                mode = normalize_mode(line);
            }
            if unit.is_empty() {
                unit = normalize_unit(line);
            }
            if analyte.is_empty() {
                analyte = normalize_analyte(line);
            }
        }
    }
    if mode.is_empty() {
        mode = normalize_mode(&header_joined);
    }
    if unit.is_empty() {
        unit = normalize_unit(&header_joined);
    }
    if unit.is_empty() {
        unit = normalize_unit(text);
    }
    if mode.is_empty() && matches!(unit.as_str(), "MPN" | "CFU") {
        mode = "DL".into();
    }
    if analyte.is_empty() {
        for line in header_lines {
            let cand = normalize_analyte(line);
            if matches!(
                cand.as_str(),
                "Fecal Coliforms"
                    | "Coliforms"
                    | "E.coli"
                    | "Enterobacteriaceae"
                    | "TPC"
                    | "Salmonella"
                    | "S.aureus"
                    | "Bacillus cereus"
                    | "Listeria monocytogenes"
                    | "Vibrio parahaemolyticus"
                    | "Vibrio cholerae"
                    | "Clostridium perfringens"
                    | "Clostridium botulinum"
                    | "Sulfite-Reducing Clostridia"
                    | "Pseudomonas aeruginosa"
                    | "Shigella"
                    | "Campylobacter"
                    | "Cronobacter"
                    | "Lactic Acid Bacteria"
                    | "Yeast-Mold"
            ) {
                analyte = cand;
                break;
            }
        }
    }

    // An optional letter belongs to the method only on the same line.
    let method_re = Regex::new(
        r"(?i)\b((?:EN\s+ISO|ISO(?:/TS|/IEC)?|TCVN|AOAC(?:\s+Official\s+Method)?|FDA\s*[/\\|.\-]?\s*BAM|BAM|SMEWW|NMKL|ASTM|APHA)\s+(?:Chapter\s+\d+[A-Za-z0-9.\-/]*|[A-Za-z0-9][A-Za-z0-9.\-/]*(?:[ \t]+[A-Z]\b)?)(?:\s*[:\-]\s*\d{2,4})*)",
    )
    .unwrap();
    let mut method = method_re
        .find(&header_joined)
        .or_else(|| method_re.find(text))
        .map(|m| normalize_method(m.as_str(), &pdf_cfg.method_colon_replacement))
        .unwrap_or_default();

    let top_date_re = Regex::new(
        r"(?i)\b(?:ngay(?:\s+(?:kiem|thu(?:\s+nghiem)?|thuc\s+hien|cay))?|date)[\s:.;_\-]*(\d{1,2}\s*[/.\-|]\s*\d{1,2}\s*[/.\-|]\s*\d{2,4})\b",
    )
    .unwrap();
    let mut date = String::new();
    for (idx, line) in top_lines.iter().enumerate() {
        let f = fold_vi_ascii(line);
        // Top-left test date sits above bottom reading/review/issue sections.
        if f.contains("thoi gian doc ket qua")
            || f.contains("nguoi tham tra")
            || f.contains("ngay tham tra")
            || f.contains("ngay ban hanh")
        {
            break;
        }
        let next_is_reviewer = top_lines
            .get(idx + 1)
            .map(|n| fold_vi_ascii(n))
            .is_some_and(|nf| nf.contains("tham tra"));
        if next_is_reviewer || is_ignored_date_line(&f) || f.contains("printing time") {
            continue;
        }
        if let Some(cap) = top_date_re.captures(&f) {
            let d = normalize_date(&cap[1], &pdf_cfg.date_format);
            if !d.is_empty() {
                date = d;
                break;
            }
        }
    }
    if date.is_empty() {
        for line in &lines {
            let f = fold_vi_ascii(line);
            if is_ignored_date_line(&f) {
                continue;
            }
            if ["thoi gian u mau", "ngay thuc hien", "ngay thu nghiem", "ngay kiem"]
                .iter().any(|kw| f.contains(kw)) {
                date = normalize_date(&f, &pdf_cfg.date_format);
                if !date.is_empty() {
                    break;
                }
            }
        }
    }

    if !pdf_cfg.default_mode.trim().is_empty() {
        let m = normalize_mode(&pdf_cfg.default_mode);
        if !m.is_empty() {
            mode = m;
        }
    }
    if !pdf_cfg.default_analyte.trim().is_empty() {
        analyte = pdf_cfg.default_analyte.trim().to_owned();
    }
    if !pdf_cfg.default_unit.trim().is_empty() {
        unit = pdf_cfg.default_unit.trim().to_owned();
    }
    if !pdf_cfg.default_method.trim().is_empty() {
        method = normalize_method(&pdf_cfg.default_method, &pdf_cfg.method_colon_replacement);
    }

    ExtractedFields {
        mode,
        analyte,
        unit,
        method,
        date,
        form_code,
    }
}
fn collapse_optional_separators(name: &str) -> String {
    let Some(stem) = name.strip_suffix(".pdf") else {
        return name.to_owned();
    };
    let mut s = stem.to_owned();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    while s.contains("-_") {
        s = s.replace("-_", "-");
    }
    while s.contains("_-") {
        s = s.replace("_-", "_");
    }
    while s.contains("  ") {
        s = s.replace("  ", " ");
    }
    let clean = s.trim_matches(|c: char| c == ' ' || c == '-' || c == '_');
    format!("{clean}.pdf")
}
pub fn filename(t: &Template, codes: &[String], elements: &[String]) -> Result<String> {
    filename_with_fields(t, codes, elements, &ExtractedFields::default())
}
pub fn filename_with_fields(
    t: &Template,
    codes: &[String],
    elements: &[String],
    fields: &ExtractedFields,
) -> Result<String> {
    ensure!(
        !t.filename_template.contains("{codes}") || !codes.is_empty(),
        "Chưa nhận diện được mã mẫu theo mẫu {}",
        t.name
    );
    ensure!(
        !t.require_elements || !elements.is_empty(),
        "Chưa xác định được chỉ tiêu có kết quả theo mẫu {}",
        t.name
    );
    ensure!(
        !t.filename_template.contains("{mode}") || !fields.mode.trim().is_empty(),
        "Chưa xác định được DL/DT theo mẫu {}",
        t.name
    );
    ensure!(
        !t.filename_template.contains("{analyte}") || !fields.analyte.trim().is_empty(),
        "Chưa xác định được chỉ tiêu theo mẫu {}",
        t.name
    );
    ensure!(
        !t.filename_template.contains("{method}") || !fields.method.trim().is_empty(),
        "Chưa xác định được phương pháp theo mẫu {}",
        t.name
    );
    ensure!(
        !t.filename_template.contains("{date}") || !fields.date.trim().is_empty(),
        "Chưa đọc được ngày góc trên trái theo mẫu {}",
        t.name
    );
    let mut s = t
        .filename_template
        .replace("{codes}", &codes.join(&t.codes_separator))
        .replace("{elements}", &elements.join(&t.elements_separator))
        .replace("{mode}", fields.mode.trim())
        .replace("{analyte}", fields.analyte.trim())
        .replace("{unit}", fields.unit.trim())
        .replace("{method}", fields.method.trim())
        .replace("{date}", fields.date.trim())
        .replace("{form_code}", &sanitize_filename_segment(&fields.form_code));
    if [
        "{mode}",
        "{analyte}",
        "{unit}",
        "{method}",
        "{date}",
        "{form_code}",
    ]
    .iter()
    .any(|tok| t.filename_template.contains(tok))
    {
        s = collapse_optional_separators(&s);
    }
    crate::testing_records::valid_name(&s)?;
    Ok(s)
}
fn plan(t: &Template, codes: Vec<String>, elements: Vec<String>, range: String) -> Plan {
    let name = filename(t, &codes, &elements);
    Plan {
        codes,
        elements,
        fields: ExtractedFields::default(),
        range,
        name: name.as_ref().cloned().unwrap_or_default(),
        warning: name.err().map(|e| e.to_string()).unwrap_or_default(),
        template: t.clone(),
    }
}
fn plan_with_fields(
    t: &Template,
    codes: Vec<String>,
    elements: Vec<String>,
    fields: ExtractedFields,
    range: String,
) -> Plan {
    let name = filename_with_fields(t, &codes, &elements, &fields);
    Plan {
        codes,
        elements,
        fields,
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
    let folded_text = fold_vi_ascii(text);
    for t in s.templates.iter().filter(|t| t.enabled) {
        let Some(p) = &t.pdf else { continue };
        let markers = p.contains_any.is_empty()
            || p
                .contains_any
                .iter()
                .any(|m| folded_text.contains(&fold_vi_ascii(m)));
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
        if p.contains_any.is_empty() && !p.extract_fields && elements.is_empty() {
            continue;
        }
        let codes = extract_codes(text, &t.code_pattern, t.uppercase_codes)?;
        let fields = if p.extract_fields {
            extract_pdf_fields(text, p)
        } else {
            ExtractedFields::default()
        };
        return Ok(Some(plan_with_fields(
            t,
            codes,
            elements,
            fields,
            String::new(),
        )));
    }
    Ok(None)
}
pub fn metadata(plan: &Plan) -> Value {
    let extract_fields = plan.template.pdf.as_ref().is_some_and(|p| p.extract_fields);
    let mut v = json!({
        "name": plan.name,
        "codes": plan.codes,
        "elements": plan.elements,
        "range": plan.range,
        "warning": plan.warning,
        "templateId": plan.template.id,
        "templateName": plan.template.name,
        "templateReady": !plan.name.is_empty(),
        "filenameTemplate": plan.template.filename_template,
        "codePattern": plan.template.code_pattern,
        "uppercaseCodes": plan.template.uppercase_codes,
        "codesSeparator": plan.template.codes_separator,
        "elementsSeparator": plan.template.elements_separator,
        "requireElements": plan.template.require_elements,
        "templatePrompt": plan.template.prompt,
        "extractFields": extract_fields,
        "fields": plan.fields,
        "kind": match plan.template.id.as_str() { "fat" => "fat", "metals" => "metals", _ => "custom" }
    });
    if let Some(p) = &plan.template.pdf {
        if extract_fields {
            v["pdfFieldsConfig"] = json!({
                "defaultMode": p.default_mode,
                "defaultAnalyte": p.default_analyte,
                "defaultUnit": p.default_unit,
                "defaultMethod": p.default_method,
                "methodColonReplacement": p.method_colon_replacement,
                "dateFormat": p.date_format
            });
        }
    }
    v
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
            ..Pdf::default()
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
        assert_eq!(from_raw("").unwrap().templates.len(), 3);
    }
    #[test]
    fn micro_iso_extracts_dl_dt_unit_method_and_top_left_date_accurately() {
        let settings = defaults();
        let coliform_text = "\
TENTAMUS VIETNAM LLC   TESTING RECORD   TM/MB/01.11/F02
TESTING CENTER         ĐỊNH LƯỢNG COLIFOM (MPN)
Ngày: 01/12/2026       ISO 4831:2006
Ngày chuẩn bị môi trường: 01/12/2026
Thời gian ủ mẫu: 16h10, 01/12/26
Sample code: 26-084883
Ngày thẩm tra: 05.12.26   Ngày ban hành: 03/01/2022";
        let plan = pdf(&settings, coliform_text, coliform_text).unwrap().unwrap();
        assert_eq!(plan.template.id, "micro_iso");
        assert_eq!(plan.name, "DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf");
        assert_eq!(plan.fields.mode, "DL");
        assert_eq!(plan.fields.analyte, "Coliforms");
        assert_eq!(plan.fields.unit, "MPN");
        assert_eq!(plan.fields.method, "ISO 4831-2006");
        let cfg = plan.template.pdf.as_ref().unwrap();
        assert_eq!(extract_pdf_fields("AOAC 980.31\nI.LC", cfg).method, "AOAC 980.31");
        assert_eq!(extract_pdf_fields("SMEWW 4500 B", cfg).method, "SMEWW 4500 B");
        assert_eq!(plan.fields.date, "01122026");

        let ecoli_text = "\
TENTAMUS VIETNAM LLC   TESTING RECORD   TM/MB/01.12/F02
Ngày: 15/11/2026       ĐỊNH LƯỢNG E.COLI (CFU)
                       ISO 16649-2:2001
Ngày thẩm tra: 20/11/2026";
        let plan = pdf(&settings, ecoli_text, ecoli_text).unwrap().unwrap();
        assert_eq!(plan.name, "DL-E.coli-CFU-ISO 16649-2-2001-15112026.pdf");

        let salmonella_text = "\
TENTAMUS VIETNAM LLC   TESTING RECORD   TM/MB/01.15/F02
Ngày: 01/12/2026       ĐỊNH TÍNH SALMONELLA
                       ISO 6579-1:2017
Ngày thẩm tra: 06/12/2026";
        let plan = pdf(&settings, salmonella_text, salmonella_text)
            .unwrap()
            .unwrap();
        assert_eq!(plan.name, "DT-Salmonella-ISO 6579-1-2017-01122026.pdf");

        let footer_only_date = "\
TENTAMUS VIETNAM LLC   TESTING RECORD   TM/MB/01.11/F02
ĐỊNH LƯỢNG COLIFOM (MPN)
ISO 4831:2006
Ngày thẩm tra: 05.12.26
Ngày ban hành: 03/01/2022";
        let plan = pdf(&settings, footer_only_date, footer_only_date)
            .unwrap()
            .unwrap();
        assert_eq!(plan.fields.date, "");
        assert_eq!(plan.name, "");
        assert!(plan.warning.contains("ngày góc trên trái"));

        let prep_only = format!("{footer_only_date}\nNgày chuẩn bị môi trường: 03/12/2026");
        assert!(pdf(&settings, &prep_only, &prep_only).unwrap().unwrap().name.is_empty());
        assert!(normalize_date("31/02/2026", "ddMMyyyy").is_empty());

        let mut no_codes_tpl = settings.templates[2].clone();
        no_codes_tpl.id = "custom_micro_valid".into();
        assert!(validate(&json!({"schemaVersion":1,"templates":[no_codes_tpl]})).is_ok());

        let mut bad_token = settings.templates[2].clone();
        bad_token.filename_template = "{mode}-{unknown}.pdf".into();
        assert!(validate(&json!({"schemaVersion":1,"templates":[bad_token]})).is_err());

        let saureus_text = "\
ĐỊNH LƯỢNG Staphylococcus aureus (MPN)
TM/MB/01.29/F01   FDA/BAM Chapter 12:2016   TENTAMUS VIETNAM LLC
Ngày kiểm: 28/11/2026
26-084156   26-084157   01010   MPN/g
Ngày chuẩn bị môi trường: 27/11/26
Thời gian ủ mẫu (Ngày/giờ): 16h, 28/11/26
Thời gian đọc kết quả (Ngày/giờ): 15h, 30/11/26
Ngày: 30/11/2026
Người thẩm tra: Lê Thùy Quyên
Ngày ban hành: 01/10/2025   Lần ban hành: 04";
        let plan = pdf(&settings, saureus_text, saureus_text).unwrap().unwrap();
        assert_eq!(
            plan.name,
            "DL-S.aureus-MPN-FDA-BAM Chapter 12-2016-28112026.pdf"
        );
        assert_eq!(plan.fields.mode, "DL");
        assert_eq!(plan.fields.analyte, "S.aureus");
        assert_eq!(plan.fields.unit, "MPN");
        assert_eq!(plan.fields.method, "FDA-BAM Chapter 12-2016");
        assert_eq!(plan.fields.date, "28112026");
        assert_eq!(plan.fields.form_code, "TM-MB-01.29-F01");

        let saureus_fallback = "\
ĐỊNH LƯỢNG Staphylococcus aureus (MPN)
TM/MB/01.29/F01   FDA/BAM Chapter 12:2016
Ngày chuẩn bị môi trường: 27/11/26
Thời gian ủ mẫu (Ngày/giờ): 16h, 28/11/26
Thời gian đọc kết quả (Ngày/giờ): 15h, 30/11/26
Ngày: 30/11/2026
Người thẩm tra: Lê Thùy Quyên
Ngày ban hành: 01/10/2025";
        let plan = pdf(&settings, saureus_fallback, saureus_fallback)
            .unwrap()
            .unwrap();
        assert_eq!(plan.fields.date, "28112026");

        let noisy_ocr = "\
ĐỊNH LƯỢNG Staphylococcus aureus (MPN)
TM/MB/01.29/F01   FDA.BAM Chapter 12:2016
Ngày kiểm 28|11|2026";
        let plan = pdf(&settings, noisy_ocr, noisy_ocr).unwrap().unwrap();
        assert_eq!(
            plan.name,
            "DL-S.aureus-MPN-FDA-BAM Chapter 12-2016-28112026.pdf"
        );
        assert_eq!(normalize_method("FDA|BAM Chapter 12:2016", "-"), "FDA-BAM Chapter 12-2016");

        let clos_text = "\
TM/MB/01.32/F01   ĐỊNH LƯỢNG CLOSTRIDIUM PERFRINGENS   TENTAMUS VIETNAM LLC
ISO 15213-2:2023
Ngày: 01/12/2026
26-084632   <10   CFU/g";
        let plan = pdf(&settings, clos_text, clos_text).unwrap().unwrap();
        assert_eq!(
            plan.name,
            "DL-Clostridium perfringens-CFU-ISO 15213-2-2023-01122026.pdf"
        );

        let bacillus_text = "\
TM/MB/01.138/F01   ĐỊNH LƯỢNG Bacillus cereus (CFU)
AOAC 980.31
Ngày kiểm: 01/12/2026
26-084794   <10   CFU/g";
        let plan = pdf(&settings, bacillus_text, bacillus_text).unwrap().unwrap();
        assert_eq!(
            plan.name,
            "DL-Bacillus cereus-CFU-AOAC 980.31-01122026.pdf"
        );
    }
}
