//! LocalPDFRenamer v13 rules, implemented in Rust and checked against reference outputs.
use chrono::NaiveDate;
use fancy_regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    sync::OnceLock,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Rules {
    pub profile: String,
    pub max_pages: usize,
    pub ocr_language: String,
    pub ocr_dpi: u64,
    pub ocr_top_ratio: f64,
    pub ocr_tesseract_config: String,
    #[serde(default = "default_provider")]
    pub ocr_provider: String,
    #[serde(default = "default_gemini_timeout")]
    pub gemini_timeout_secs: u64,
    #[serde(default = "default_gemini_pages")]
    pub gemini_max_pages: usize,
    #[serde(default = "default_cache_enabled")]
    pub ocr_cache_enabled: bool,
    pub scan_workers: usize,
    pub scan_scope: String,
    pub document_joiner: String,
    pub templates: BTreeMap<String, String>,
    pub template: String,
    pub no_vehicle_template: String,
    pub no_customer_sample_template: String,
    pub fallback_template: String,
    pub company_remove_terms: Vec<String>,
    pub company_aliases: BTreeMap<String, String>,
    pub fields: BTreeMap<String, Vec<String>>,
    pub labels: BTreeMap<String, Vec<String>>,
}
fn default_provider() -> String { "local".into() }
fn default_gemini_timeout() -> u64 { 25 }
fn default_gemini_pages() -> usize { 3 }
fn default_cache_enabled() -> bool { true }

impl Default for Rules {
    fn default() -> Self {
        serde_json::from_str(include_str!("../assets/pdf_rename_rules.json"))
            .expect("embedded v13 rules")
    }
}

impl Rules {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        if !value.is_object() {
            return Err("Rules phải là một đối tượng JSON.".into());
        }
        let mut merged = serde_json::to_value(Self::default()).unwrap();
        for (key, value) in value.as_object().unwrap() {
            if ["templates", "fields", "labels", "company_aliases"].contains(&key.as_str()) {
                let object = value
                    .as_object()
                    .ok_or_else(|| format!("{key} phải là một đối tượng JSON."))?;
                for (name, content) in object {
                    merged[key][name] = content.clone();
                }
            } else {
                merged[key] = value.clone();
            }
        }
        let mut rules: Self =
            serde_json::from_value(merged).map_err(|e| format!("Rules không hợp lệ: {e}"))?;
        // v13 generates report patterns from its editable labels and disallows
        // ambiguous labels such as 'Số'/'No.' that can capture unrelated fields.
        rules
            .labels
            .entry("document_no".into())
            .or_default()
            .retain(|label| !unsafe_label(label));
        let defaults = Self::default();
        for (key, labels) in &rules.labels {
            let custom_pattern = value["fields"]
                .get(key)
                .is_some_and(|patterns| patterns != &json!(defaults.fields.get(key)));
            if key == "document_no"
                || (!custom_pattern
                    && labels != &defaults.labels.get(key).cloned().unwrap_or_default())
            {
                rules
                    .fields
                    .insert(key.clone(), labels_to_patterns(labels, key));
            }
        }
        if rules.document_joiner == "_" {
            rules.document_joiner = ", ".into();
        }
        rules.validate()?;
        Ok(rules)
    }

    pub fn effective(&self, body: &Value) -> Result<Self, String> {
        let mut value = serde_json::to_value(self).unwrap();
        for key in [
            "profile",
            "max_pages",
            "ocr_language",
            "ocr_dpi",
            "ocr_top_ratio",
            "ocr_tesseract_config",
            "ocr_provider",
            "gemini_timeout_secs",
            "gemini_max_pages",
            "ocr_cache_enabled",
            "scan_workers",
            "scan_scope",
        ] {
            if let Some(v) = body.get(key) {
                value[key] = v.clone();
            }
        }
        if let Some(terms) = body.get("removeTerms") {
            value["company_remove_terms"] = terms.clone();
        }
        let profile = value["profile"].as_str().unwrap_or("standard").to_owned();
        let template = body["template"].as_str().unwrap_or("").trim();
        value["template"] = if template.is_empty() {
            value["templates"][&profile].clone()
        } else {
            json!(template)
        };
        let result: Self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        result.validate()?;
        Ok(result)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !["local", "auto", "gemini"].contains(&self.ocr_provider.as_str()) {
            return Err("Bộ đọc OCR phải là local, auto hoặc gemini.".into());
        }
        if !(5..=90).contains(&self.gemini_timeout_secs) || !(1..=20).contains(&self.gemini_max_pages) {
            return Err("Gemini: thời gian chờ 5–90 giây, tối đa 1–20 trang/PDF.".into());
        }
        if !["standard", "vehicle_report", "customer_sample"].contains(&self.profile.as_str()) {
            return Err("Profile không hợp lệ.".into());
        }
        if self.max_pages == 0 || self.max_pages > 1000 {
            return Err("Số trang phải từ 1 đến 1000.".into());
        }
        if !(1..=16).contains(&self.scan_workers) {
            return Err("Luồng xử lý phải từ 1 đến 16.".into());
        }
        if !(72..=600).contains(&self.ocr_dpi) {
            return Err("DPI phải từ 72 đến 600.".into());
        }
        if !self.ocr_top_ratio.is_finite() || !(0.2..=1.0).contains(&self.ocr_top_ratio) {
            return Err("ocr_top_ratio phải từ 0.2 đến 1.".into());
        }
        if !["all", "first"].contains(&self.scan_scope.as_str()) {
            return Err("Đọc phải là all hoặc first.".into());
        }
        if self.ocr_language.is_empty()
            || !self
                .ocr_language
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_+".contains(c))
        {
            return Err("Ngôn ngữ OCR không hợp lệ.".into());
        }
        crate::native_pdf::split_options(&self.ocr_tesseract_config)?;
        for (field, patterns) in &self.fields {
            for pattern in patterns {
                compile(pattern).map_err(|e| format!("Regex {field}: {e}"))?;
            }
        }
        for template in self.templates.values().chain([
            &self.template,
            &self.no_vehicle_template,
            &self.no_customer_sample_template,
            &self.fallback_template,
        ]) {
            format_template(
                template,
                &template_values(Path::new("file.pdf"), &BTreeMap::new(), self),
            )?;
        }
        Ok(())
    }
}

fn unsafe_label(label: &str) -> bool {
    [
        "no.",
        "no",
        "ký hiệu",
        "số",
        "number",
        "so",
        "ky hieu",
        "serial",
    ]
    .contains(&label.to_lowercase().trim_matches([' ', '.', ':']))
}

fn labels_to_patterns(labels: &[String], key: &str) -> Vec<String> {
    let mut labels: Vec<&str> = labels
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && (key != "document_no" || !unsafe_label(s)))
        .collect();
    if labels.is_empty() {
        return Rules::default()
            .fields
            .get(key)
            .cloned()
            .unwrap_or_default();
    }
    labels.sort_by_key(|s| std::cmp::Reverse(s.chars().count()));
    let group = labels
        .iter()
        .map(|label| regex::escape(label).replace(' ', r"\s*"))
        .collect::<Vec<_>>()
        .join("|");
    match key {
        "date" => vec![
            format!(r"(?:{group})\s*(?:/|:)?\s*(\d{{1,2}})[/-](\d{{1,2}})[/-](\d{{2,4}})"),
            r"(\d{1,2})[/-](\d{1,2})[/-](\d{4})".into(),
        ],
        "tax_code" => vec![format!(r"(?:{group})\s*[:\-]?\s*([0-9\- ]{{8,20}})")],
        "vehicle_no" => vec![format!(r"(?:{group})\s*[:\-]?\s*([^\r\n]{{4,30}})")],
        "company" => vec![format!(r"(?:{group})[ \t]*[:\-]?[ \t]*([^\r\n]{{2,120}})")],
        _ => vec![format!(r"(?:{group})\s*[:\-]?\s*([A-Z0-9][^\r\n]{{2,}})")],
    }
}

fn compile(pattern: &str) -> Result<Regex, String> {
    fancy_regex::RegexBuilder::new(&format!("(?im){pattern}"))
        .backtrack_limit(1_000_000)
        .build()
        .map_err(|e| e.to_string())
}

fn pattern(name: &str) -> &'static Regex {
    static PATTERNS: OnceLock<BTreeMap<String, Regex>> = OnceLock::new();
    &PATTERNS.get_or_init(|| {
        let data: BTreeMap<String, String> =
            serde_json::from_str(include_str!("../assets/pdf_rename_patterns.json")).unwrap();
        data.into_iter()
            .map(|(name, value)| (name, compile(&value).expect("v13 pattern")))
            .collect()
    })[name]
}

pub fn ascii(value: &str) -> String {
    value
        .replace('Đ', "D")
        .replace('đ', "d")
        .nfkd()
        .filter(char::is_ascii)
        .collect()
}

fn whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clean_filename(value: &str, max_len: usize) -> String {
    let value = whitespace(&ascii(value));
    let value: String = value
        .chars()
        .map(|c| {
            if "/\\".contains(c) {
                '.'
            } else if "<>:\"|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let value = regex::Regex::new(r"\s*-\s*")
        .unwrap()
        .replace_all(&value, "-");
    let value = regex::Regex::new("-{2,}")
        .unwrap()
        .replace_all(&value, "-")
        .into_owned();
    let trim = |s: &str| s.trim_matches([' ', '.', '-', '_']).to_string();
    let value = trim(&trim(&value).chars().take(max_len).collect::<String>());
    if value.is_empty() {
        "unnamed".into()
    } else {
        value
    }
}

fn snl(value: &str) -> bool {
    regex::Regex::new(r"(?i)S\s*N\s*L").unwrap().is_match(value)
}

pub fn valid_document(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && !snl(value)
        && value.len() >= 3
        && value.chars().any(|c| c.is_ascii_digit())
        && (!value.chars().all(|c| c.is_ascii_digit()) || value.len() >= 5)
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c.is_uppercase())
}

fn clean_document(value: &str) -> String {
    if snl(value) {
        return String::new();
    }
    let line = value.lines().next().unwrap_or("");
    let end = pattern("DOCUMENT_STOP_RE")
        .find(line)
        .ok()
        .flatten()
        .filter(|m| m.start() > 0)
        .map_or(line.len(), |m| m.start());
    let line = line[..end].trim();
    let compact = Regex::new(r"(?<=[A-Za-z0-9])\s+(?=[A-Za-z0-9(/-])")
        .unwrap()
        .replace_all(line, "")
        .into_owned();
    for candidate in [&compact, line] {
        for found in pattern("DOCUMENT_TOKEN_RE").captures_iter(candidate) {
            let Ok(found) = found else {
                break;
            };
            if let Some(token) = found.get(1) {
                let clean =
                    clean_filename(token.as_str().trim_matches([' ', '.', ',', ':', ';']), 240);
                let clean = regex::Regex::new(r"(?i)\((SN)I\)")
                    .unwrap()
                    .replace_all(&clean, "(${1}1)")
                    .into_owned();
                if valid_document(&clean) {
                    return clean;
                }
            }
        }
    }
    String::new()
}

pub fn clean_company(value: &str) -> String {
    let line = value
        .lines()
        .next()
        .unwrap_or("")
        .trim_matches([' ', '|', ':', ';', '-']);
    let prefix = regex::Regex::new(
        r"(?i)^\s*(?:/)?\s*(?:Client[’']?s\s*name|Tên\s*khách\s*hàng|Customer\s*name)\s*[:\-]?\s*",
    )
    .unwrap();
    let value = prefix.replace(line, "");
    if pattern("COMPANY_STOP_RE").is_match(&value).unwrap_or(false) {
        return String::new();
    }
    let value = value
        .split('/')
        .next()
        .unwrap_or("")
        .trim_matches([' ', '|', ':', ';', '-']);
    if value.is_empty() {
        return String::new();
    }
    let clean = clean_filename(value, 120);
    if clean == "unnamed" {
        String::new()
    } else {
        clean
    }
}

fn company_from_match(text: &str, captures: &Captures<'_>) -> String {
    let Some(found) = captures.get(1) else {
        return String::new();
    };
    let mut value = found.as_str().trim().to_string();
    let mut continuation = false;
    let extra_stop = regex::Regex::new(r"(?i)\b(?:address|dia\s*chi|địa\s*chỉ|tax\s*code|mã\s*số\s*thuế|sample\s*information|thông\s*tin\s*mẫu|ngày|date|số\s*xe)\b").unwrap();
    for line in text[found.end()..].lines() {
        let line = line.trim_matches([' ', '|', ':', '-']);
        if line.is_empty() {
            continue;
        }
        if pattern("COMPANY_STOP_RE").is_match(line).unwrap_or(false) || extra_stop.is_match(line) {
            break;
        }
        if let Some((before, _)) = line.split_once('/') {
            let before = before.trim_matches([' ', '|', ':', '-']);
            if !before.is_empty() {
                value.push(' ');
                value.push_str(before);
            }
            break;
        }
        if continuation {
            break;
        }
        value.push(' ');
        value.push_str(line);
        continuation = true;
    }
    value
}

fn alias_key(value: &str) -> String {
    whitespace(
        &regex::Regex::new("[^A-Z0-9]+")
            .unwrap()
            .replace_all(&ascii(value).to_uppercase(), " "),
    )
}

pub fn shorten_company(value: &str, rules: &Rules) -> String {
    let full = clean_company(value);
    if full.is_empty() {
        return full;
    }
    let wanted = alias_key(&full);
    for (key, alias) in &rules.company_aliases {
        if alias_key(key) == wanted && !alias.trim().is_empty() {
            return clean_filename(alias, 48).to_uppercase();
        }
    }
    let mut short = whitespace(
        &regex::Regex::new(r"[.,;:/\\|&()]+")
            .unwrap()
            .replace_all(&ascii(&full).to_uppercase(), " "),
    );
    let mut terms = rules.company_remove_terms.clone();
    terms.sort_by_key(|s| std::cmp::Reverse(s.chars().count()));
    for term in terms {
        let key = alias_key(&term);
        if key.is_empty() {
            continue;
        }
        let pattern = format!(
            r"\b{}\b",
            key.split_whitespace()
                .map(regex::escape)
                .collect::<Vec<_>>()
                .join(r"\s+")
        );
        short = regex::Regex::new(&pattern)
            .unwrap()
            .replace_all(&short, " ")
            .into_owned();
    }
    short = pattern("COMPANY_GENERIC_RE")
        .replace_all(&whitespace(&short), " ")
        .into_owned();
    short = whitespace(&short);
    if short.is_empty() {
        short = ascii(&full).to_uppercase();
    }
    if short.len() > 48 {
        let mut words = Vec::new();
        let mut length = 0;
        for word in short.split_whitespace() {
            let next = length + word.len() + usize::from(!words.is_empty());
            if next > 48 {
                break;
            }
            words.push(word);
            length = next;
        }
        short = if words.is_empty() {
            short.chars().take(48).collect()
        } else {
            words.join(" ")
        };
    }
    clean_filename(&short, 48).to_uppercase()
}

fn clean_vehicle(value: &str) -> String {
    let line = value.lines().next().unwrap_or("").trim();
    let stop = regex::Regex::new(r"(?i)\s+(?:Số\s*mooc|So\s*mooc|Mooc\s*number|Số\s*cont|So\s*cont|Container\s*number|Ngày|Ngay|Date)\b").unwrap();
    let line = &line[..stop.find(line).map_or(line.len(), |m| m.start())];
    let upper = line.to_uppercase();
    let candidate = pattern("VEHICLE_CANDIDATE_RE")
        .find(&upper)
        .ok()
        .flatten()
        .map_or(upper.as_str(), |m| m.as_str());
    let compact: String = candidate
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    if regex::Regex::new(r"^\d{2}[A-Z]{1,2}\d{5,6}$")
        .unwrap()
        .is_match(&compact)
    {
        compact
    } else {
        String::new()
    }
}

fn clean_sample(value: &str) -> String {
    let line = value.lines().next().unwrap_or("").trim();
    let stop = regex::Regex::new(r"(?i)\s+(?:Không\s*niêm\s*phong|No\s*seal|Mô\s*tả|Mô\s*tả\s*mẫu|Ngày|Date|Địa\s*chỉ|Address)\b").unwrap();
    let line = &line[..stop.find(line).map_or(line.len(), |m| m.start())];
    let clean: String = line
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "._/-".contains(*c))
        .collect();
    let clean = clean.trim_matches(['.', '_', '/', '-']);
    if clean.is_empty() {
        String::new()
    } else {
        clean_filename(clean, 80)
    }
}

fn document_values(values: &[String]) -> Vec<String> {
    let mut compact = Vec::new();
    for value in values {
        if snl(value)
            || (value.len() < 10
                && values
                    .iter()
                    .any(|other| other != value && other.starts_with(value)))
        {
            continue;
        }
        if !compact.contains(value) {
            compact.push(value.clone());
        }
    }
    let base_re = regex::Regex::new(r"^(\d{6,})-\d").unwrap();
    let mut bases = Vec::new();
    for value in &compact {
        if let Some(found) = base_re.captures(value) {
            bases.push(found[1].to_owned());
        }
    }
    if !bases.is_empty() {
        let base = bases
            .iter()
            .max_by_key(|base| bases.iter().filter(|item| *item == *base).count())
            .unwrap();
        let prefix = format!("{base}-");
        for value in compact.iter_mut().skip(1) {
            if value.starts_with(&prefix) {
                *value = value[prefix.len()..].to_string();
            }
        }
    }
    compact
}

pub type Fields = BTreeMap<String, String>;

pub fn extract_fields(text: &str, rules: &Rules) -> Result<Fields, String> {
    let mut fields = BTreeMap::new();
    for (field, patterns) in &rules.fields {
        let mut value = String::new();
        let mut documents = Vec::new();
        let mut seen = HashSet::new();
        let all_documents = field == "document_no" && rules.scan_scope == "all";
        for source in patterns {
            let regex = compile(source)?;
            for found in regex.captures_iter(text) {
                let found = found.map_err(|e| format!("Regex {field}: {e}"))?;
                let raw = found.get(1).map_or("", |m| m.as_str());
                if all_documents {
                    let document = clean_document(raw);
                    if valid_document(&document) && seen.insert(document.to_lowercase()) {
                        documents.push(document);
                    }
                    continue;
                }
                value = match field.as_str() {
                    "date" if found.len() >= 4 => {
                        let part = |i| found.get(i).map_or("", |m| m.as_str());
                        let mut year: i32 = part(3).parse().unwrap_or(0);
                        if part(3).len() == 2 {
                            year += 2000;
                        }
                        NaiveDate::from_ymd_opt(
                            year,
                            part(2).parse().unwrap_or(0),
                            part(1).parse().unwrap_or(0),
                        )
                        .map_or(String::new(), |date| date.format("%Y%m%d").to_string())
                    }
                    "document_no" => clean_document(raw),
                    "company" => clean_company(&company_from_match(text, &found)),
                    "vehicle_no" => clean_vehicle(raw),
                    "customer_sample_code" => clean_sample(&format!("TFR{raw}")),
                    _ => clean_filename(raw, 80),
                };
                // v13 uses the first match for ordinary fields and all candidates for company/vehicle/TFR.
                if !value.is_empty()
                    || !["company", "vehicle_no", "customer_sample_code"].contains(&field.as_str())
                {
                    break;
                }
            }
            if !all_documents && !value.is_empty() {
                break;
            }
        }
        if all_documents {
            value = document_values(&documents).join(", ");
        }
        fields.insert(field.clone(), value);
    }
    Ok(fields)
}

fn template_values(path: &Path, fields: &Fields, rules: &Rules) -> Fields {
    let mut values = fields.clone();
    let full = fields.get("company").cloned().unwrap_or_default();
    let short = shorten_company(&full, rules);
    for key in ["company", "company_short"] {
        values.insert(key.into(), short.clone());
    }
    values.insert("company_full".into(), full);
    values.insert(
        "old_name".into(),
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    );
    for key in [
        "date",
        "document_no",
        "tax_code",
        "vehicle_no",
        "customer_sample_code",
    ] {
        values.entry(key.into()).or_default();
    }
    values.insert("report_no".into(), values["document_no"].clone());
    for key in ["sample_code", "customer_sample_code_full"] {
        values.insert(key.into(), values["customer_sample_code"].clone());
    }
    values
}

fn format_template(template: &str, values: &Fields) -> Result<String, String> {
    let mut result = String::new();
    let mut chars = template.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                result.push('{');
                continue;
            }
            let mut name = String::new();
            let mut closed = false;
            for ch in chars.by_ref() {
                if ch == '}' {
                    closed = true;
                    break;
                }
                name.push(ch);
            }
            if !closed {
                return Err("Mẫu tên có dấu { chưa đóng.".into());
            }
            result.push_str(
                values
                    .get(&name)
                    .ok_or_else(|| format!("Biến không hợp lệ trong mẫu tên: {name}"))?,
            );
        } else if ch == '}' {
            if chars.peek() != Some(&'}') {
                return Err("Mẫu tên có dấu } không hợp lệ.".into());
            }
            chars.next();
            result.push('}');
        } else {
            result.push(ch);
        }
    }
    Ok(result)
}

pub fn build_name(path: &Path, fields: &Fields, rules: &Rules) -> Result<String, String> {
    let values = template_values(path, fields, rules);
    let template = if rules.profile == "vehicle_report" && values["vehicle_no"].is_empty() {
        &rules.no_vehicle_template
    } else if rules.profile == "customer_sample" && values["customer_sample_code"].is_empty() {
        &rules.no_customer_sample_template
    } else {
        &rules.template
    };
    let stem = format_template(template, &values)
        .or_else(|_| format_template(&rules.fallback_template, &values))?;
    let stem = clean_filename(&stem, 240);
    let stem = if stem == clean_filename(template, 240) {
        clean_filename(&format_template(&rules.fallback_template, &values)?, 240)
    } else {
        stem
    };
    Ok(format!("{stem}.pdf"))
}

pub fn unique_target(source: &Path, name: &str) -> Result<(String, String), String> {
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
        || name.trim_matches([' ', '.']).is_empty()
    {
        return Err("Tên PDF không hợp lệ.".into());
    }
    let target = source.with_file_name(name);
    if target.to_string_lossy().to_lowercase() == source.to_string_lossy().to_lowercase() {
        return Ok((name.into(), "unchanged".into()));
    }
    if !target.exists() {
        return Ok((name.into(), "ready".into()));
    }
    let stem = target.file_stem().unwrap_or_default().to_string_lossy();
    let suffix = target.extension().unwrap_or_default().to_string_lossy();
    for index in 2..999 {
        let candidate = format!("{stem}_{index}.{suffix}");
        if !source.with_file_name(&candidate).exists() {
            return Ok((candidate, "ready".into()));
        }
    }
    Ok((name.into(), "conflict".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v13_reference_results() {
        let data: Value = serde_json::from_str(include_str!("../tests/v13-golden.json")).unwrap();
        for case in data["cases"].as_array().unwrap() {
            let mut config = serde_json::to_value(Rules::default()).unwrap();
            for (key, value) in case["overrides"].as_object().unwrap() {
                config[key] = value.clone();
            }
            if case["overrides"].get("template").is_none() {
                config["template"] =
                    config["templates"][config["profile"].as_str().unwrap()].clone();
            }
            let rules = Rules::from_value(&config).unwrap();
            let fields = extract_fields(case["text"].as_str().unwrap(), &rules).unwrap();
            assert_eq!(json!(fields), case["fields"], "fields: {}", case["id"]);
            if let Some(name) = case["newName"].as_str() {
                assert_eq!(
                    build_name(Path::new("Original document.pdf"), &fields, &rules).unwrap(),
                    name,
                    "name: {}",
                    case["id"]
                );
            }
        }
        for case in data["helpers"].as_array().unwrap() {
            let value = case["value"].as_str().unwrap();
            assert_eq!(
                clean_company(value),
                case["company"].as_str().unwrap(),
                "clean: {value}"
            );
            assert_eq!(
                shorten_company(value, &Rules::default()),
                case["short"].as_str().unwrap(),
                "short: {value}"
            );
            assert_eq!(
                clean_filename(value, 240),
                case["filename"].as_str().unwrap(),
                "file: {value}"
            );
        }
    }
}
