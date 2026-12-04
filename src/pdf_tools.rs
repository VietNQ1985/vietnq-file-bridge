use lopdf::{Bookmark, Document, Object, ObjectId};
use parking_lot::Mutex;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static LAST_RENAME_UNDO: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();

fn undo_store() -> &'static Mutex<Vec<(String, String)>> {
    LAST_RENAME_UNDO.get_or_init(|| Mutex::new(Vec::new()))
}

// ============================================================================
// 1. MERGE PDF (Fast native Rust using lopdf — no Python/PyPDF2 needed)
// ============================================================================
pub fn merge_pdf_files(inputs: &[String], output_path: &Path) -> Result<(usize, usize), String> {
    if inputs.len() < 2 {
        return Err("Cần chọn ít nhất 2 file PDF để nối.".to_string());
    }

    let mut documents: Vec<Document> = Vec::with_capacity(inputs.len());
    for raw in inputs {
        let actual = crate::win_fs::resolve_actual_path(raw);
        if !actual.is_file() {
            return Err(format!("Không tìm thấy file PDF: {}", raw));
        }
        let doc = Document::load(&actual)
            .map_err(|e| format!("Không đọc được PDF '{}': {}", actual.file_name().unwrap_or_default().to_string_lossy(), e))?;
        documents.push(doc);
    }

    let mut max_id = 1u32;
    let mut pagenum = 1u32;
    let mut documents_pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut document = Document::with_version("1.5");

    for mut doc in documents {
        let mut first = false;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        for (_, object_id) in doc.get_pages() {
            if !first {
                let bookmark = Bookmark::new(
                    format!("Page_{}", pagenum),
                    [0.0, 0.0, 1.0],
                    0,
                    object_id,
                );
                document.add_bookmark(bookmark, None);
                first = true;
                pagenum += 1;
            }
            if let Ok(obj) = doc.get_object(object_id) {
                documents_pages.insert(object_id, obj.to_owned());
            }
        }
        documents_objects.extend(doc.objects);
    }

    let mut catalog_object: Option<(ObjectId, Object)> = None;
    let mut pages_object: Option<(ObjectId, Object)> = None;

    for (object_id, object) in documents_objects.iter() {
        match object.type_name().unwrap_or(b"") {
            b"Catalog" => {
                catalog_object = Some((
                    if let Some((id, _)) = catalog_object { id } else { *object_id },
                    object.clone(),
                ));
            }
            b"Pages" => {
                if let Ok(dictionary) = object.as_dict() {
                    let mut dictionary = dictionary.clone();
                    if let Some((_, ref obj)) = pages_object {
                        if let Ok(old_dict) = obj.as_dict() {
                            dictionary.extend(old_dict);
                        }
                    }
                    pages_object = Some((
                        if let Some((id, _)) = pages_object { id } else { *object_id },
                        Object::Dictionary(dictionary),
                    ));
                }
            }
            b"Page" | b"Outlines" | b"Outline" => {}
            _ => {
                document.objects.insert(*object_id, object.clone());
            }
        }
    }

    let Some(pages_obj) = pages_object else {
        return Err("Không tìm thấy cấu trúc trang PDF hợp lệ.".to_string());
    };

    for (object_id, object) in documents_pages.iter() {
        if let Ok(dictionary) = object.as_dict() {
            let mut dictionary = dictionary.clone();
            dictionary.set("Parent", pages_obj.0);
            document
                .objects
                .insert(*object_id, Object::Dictionary(dictionary));
        }
    }

    let Some(catalog_obj) = catalog_object else {
        return Err("Không tìm thấy PDF Catalog hợp lệ.".to_string());
    };

    let total_pages = documents_pages.len();
    if let Ok(dictionary) = pages_obj.1.as_dict() {
        let mut dictionary = dictionary.clone();
        dictionary.set("Count", total_pages as u32);
        dictionary.set(
            "Kids",
            documents_pages
                .keys()
                .map(|&id| Object::Reference(id))
                .collect::<Vec<_>>(),
        );
        document
            .objects
            .insert(pages_obj.0, Object::Dictionary(dictionary));
    }

    if let Ok(dictionary) = catalog_obj.1.as_dict() {
        let mut dictionary = dictionary.clone();
        dictionary.set("Pages", pages_obj.0);
        dictionary.remove(b"Outlines");
        document
            .objects
            .insert(catalog_obj.0, Object::Dictionary(dictionary));
    }

    document.trailer.set("Root", catalog_obj.0);
    document.max_id = document.objects.len() as u32;
    document.renumber_objects();
    document.adjust_zero_pages();

    if let Some(n) = document.build_outline() {
        if let Ok(Object::Dictionary(ref mut dict)) = document.get_object_mut(catalog_obj.0) {
            dict.set("Outlines", Object::Reference(n));
        }
    }
    document.compress();

    if let Some(parent) = output_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    document
        .save(output_path)
        .map_err(|e| format!("Không lưu được file PDF đã nối: {}", e))?;

    Ok((inputs.len(), total_pages))
}

// ============================================================================
// 2. SMART RENAME PDF (Ported from LocalPDFRenamer v13 rules.json)
// ============================================================================
const DEFAULT_REMOVE_TERMS: &[&str] = &[
    "CONG TY CO PHAN CHE BIEN VA DICH VU",
    "CONG TY TNHH KINH DOANH XUAT NHAP KHAU",
    "CONG TY CO PHAN XUAT NHAP KHAU",
    "CONG TY TRACH NHIEM HUU HAN",
    "CONG TY CO PHAN",
    "CONG TY TNHH",
    "TNHH MOT THANH VIEN",
    "DOANH NGHIEP TU NHAN",
    "MOT THANH VIEN",
    "XUAT NHAP KHAU",
    "CONG TY",
    "CO PHAN",
    "TNHH",
    "DNTN",
];

fn strip_vietnamese_diacritics(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ' | 'ặ' | 'ẳ' | 'ẵ' => 'a',
            'À' | 'Á' | 'Ạ' | 'Ả' | 'Ã' | 'Â' | 'Ầ' | 'Ấ' | 'Ậ' | 'Ẩ' | 'Ẫ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ặ' | 'Ẳ' | 'Ẵ' => 'A',
            'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' => 'e',
            'È' | 'É' | 'Ẹ' | 'Ẻ' | 'Ẽ' | 'Ê' | 'Ề' | 'Ế' | 'Ệ' | 'Ể' | 'Ễ' => 'E',
            'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' => 'i',
            'Ì' | 'Í' | 'Ị' | 'Ỉ' | 'Ĩ' => 'I',
            'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ' | 'ợ' | 'ở' | 'ỡ' => 'o',
            'Ò' | 'Ó' | 'Ọ' | 'Ỏ' | 'Õ' | 'Ô' | 'Ồ' | 'Ố' | 'Ộ' | 'Ổ' | 'Ỗ' | 'Ơ' | 'Ờ' | 'Ớ' | 'Ợ' | 'Ở' | 'Ỡ' => 'O',
            'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' => 'u',
            'Ù' | 'Ú' | 'Ụ' | 'Ủ' | 'Ũ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ự' | 'Ử' | 'Ữ' => 'U',
            'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
            'Ỳ' | 'Ý' | 'Ỵ' | 'Ỷ' | 'Ỹ' => 'Y',
            'đ' => 'd',
            'Đ' => 'D',
            other => other,
        };
        out.push(mapped);
    }
    out
}

fn sanitize_filename_part(s: &str) -> String {
    let clean: String = s
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            _ => c,
        })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shorten_company_name(raw: &str, custom_remove: &[String]) -> String {
    // Take only Vietnamese part before '/' if bilingual
    let before_slash = raw.split('/').next().unwrap_or(raw).trim();
    // Strip trailing customer code after " - " like " - HN1259" or " - DL0205"
    let base = before_slash.split(" - ").next().unwrap_or(before_slash).trim();
    let mut upper = strip_vietnamese_diacritics(base).to_ascii_uppercase();
    upper = upper
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == ' ' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let mut terms: Vec<String> = if custom_remove.is_empty() {
        DEFAULT_REMOVE_TERMS.iter().map(|s| s.to_string()).collect()
    } else {
        custom_remove
            .iter()
            .map(|s| strip_vietnamese_diacritics(s).to_ascii_uppercase())
            .filter(|s| !s.trim().is_empty())
            .collect()
    };
    // Longer phrases first!
    terms.sort_by(|a, b| b.len().cmp(&a.len()));

    for term in &terms {
        let padded = format!(" {} ", upper);
        let needle = format!(" {} ", term.trim());
        if padded.contains(&needle) {
            upper = padded.replace(&needle, " ").split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    sanitize_filename_part(&upper)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub path: String,
    pub old_name: String,
    pub new_name: String,
    pub document_no: String,
    pub company_full: String,
    pub company_short: String,
    pub vehicle_no: String,
    pub customer_sample_code: String,
    pub status: String, // "ready" | "check"
    pub note: String,
}

fn extract_page1_text(path: &Path) -> String {
    let Ok(doc) = Document::load(path) else {
        return String::new();
    };
    let pages = doc.get_pages();
    if pages.is_empty() {
        return String::new();
    }
    let first_page = *pages.keys().min().unwrap_or(&1);
    doc.extract_text(&[first_page]).unwrap_or_default()
}

fn extract_field_regex(text: &str, patterns: &[&str]) -> String {
    for pat in patterns {
        if let Ok(re) = Regex::new(pat) {
            if let Some(caps) = re.captures(text) {
                if let Some(m) = caps.get(1) {
                    let val = m.as_str().trim();
                    if !val.is_empty() {
                        return val.to_string();
                    }
                }
            }
        }
    }
    String::new()
}

fn parse_pdf_rename_item(
    path: &Path,
    profile: &str,
    custom_template: &str,
    custom_remove: &[String],
) -> RenamePreviewItem {
    let old_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let old_stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let text = extract_page1_text(path);
    if text.trim().chars().count() < 25 {
        return RenamePreviewItem {
            path: path.to_string_lossy().into_owned(),
            old_name: old_name.clone(),
            new_name: old_name,
            document_no: String::new(),
            company_full: String::new(),
            company_short: String::new(),
            vehicle_no: String::new(),
            customer_sample_code: String::new(),
            status: "check".to_string(),
            note: "PDF scan ít text — cần kiểm tra / nhập tay".to_string(),
        };
    }

    let doc_no = sanitize_filename_part(&extract_field_regex(
        &text,
        &[
            r"(?i)(?:Báo\s*cáo\s*số\s*/\s*Report\s*No\.?|Report\s*No\.?)\s*[:\-]?\s*([A-Z0-9][A-Z0-9._/\-]{3,32})",
            r"(?i)(?:Mã\s*số\s*PYC\s*/\s*Request\s*No\.?|Request\s*No\.?)\s*[:\-]?\s*([A-Z0-9][A-Z0-9._/\-]{3,32})",
            r"(?i)(?:Báo\s*cáo\s*số|Analysis\s*Report\s*No\.?|Test\s*Report\s*No\.?|Certificate\s*No\.?)\s*[:\-]?\s*([A-Z0-9][A-Z0-9._/\-]{3,32})",
        ],
    ));

    let company_full = extract_field_regex(
        &text,
        &[
            r"(?i)(?:Tên\s*khách\s*hàng\s*/\s*Client[’']?s\s*name|Client[’']?s\s*name|Customer\s*name|Tên\s*khách\s*hàng)[ \t]*[:\-]?[ \t]*([^\r\n]{2,140})",
            r"(?i)(?:Công\s*ty|CONG\s*TY|Company)\s*[:\-]?\s+([^\r\n]{4,140})",
        ],
    );
    let company_short = shorten_company_name(&company_full, custom_remove);

    let vehicle_no = sanitize_filename_part(&extract_field_regex(
        &text,
        &[
            r"(?i)(?:Số\s*xe\s*/?\s*Truck\s*plate\s*number|Số\s*xe|Truck\s*plate\s*number|Vehicle\s*(?:No\.?|number)|BKS|Biển\s*số(?:\s*xe)?)\s*[:\-]?\s*([A-Z0-9][A-Z0-9.\- ]{3,24})",
        ],
    ));

    let customer_sample_code = sanitize_filename_part(&extract_field_regex(
        &text,
        &[r"(?i)\b(TFR\s*[A-Z0-9][A-Z0-9._/\-]*)"],
    ))
    .replace(' ', "");

    let tpl = if !custom_template.trim().is_empty() {
        custom_template.trim().to_string()
    } else {
        match profile {
            "vehicle_report" => {
                if vehicle_no.is_empty() {
                    "AR_{document_no}_{company}_FINAL".to_string()
                } else {
                    "AR_{document_no}_{company}_{vehicle_no}_FINAL".to_string()
                }
            }
            "customer_sample" => "AR_{document_no}_{company}_{customer_sample_code}_FINAL".to_string(),
            _ => "AR_{document_no}_{company}_FINAL".to_string(),
        }
    };

    let mut missing = Vec::new();
    if doc_no.is_empty() {
        missing.push("Số báo cáo");
    }
    if company_short.is_empty() {
        missing.push("Tên khách hàng");
    }
    if profile == "customer_sample" && customer_sample_code.is_empty() {
        missing.push("Mã TFR");
    }

    let rendered = tpl
        .replace("{document_no}", &doc_no)
        .replace("{company}", &company_short)
        .replace("{company_short}", &company_short)
        .replace("{company_full}", &sanitize_filename_part(&company_full))
        .replace("{vehicle_no}", &vehicle_no)
        .replace("{customer_sample_code}", &customer_sample_code)
        .replace("{sample_code}", &customer_sample_code)
        .replace("{old_name}", &old_stem);

    let clean_stem = sanitize_filename_part(&rendered)
        .replace("__", "_")
        .trim_matches('_')
        .to_string();

    let (status, note, new_name) = if !missing.is_empty() || clean_stem.is_empty() {
        (
            "check".to_string(),
            format!("Thiếu: {}", missing.join(", ")),
            if clean_stem.is_empty() { old_name.clone() } else { format!("{}.pdf", clean_stem) },
        )
    } else {
        let final_name = format!("{}.pdf", clean_stem);
        let note_str = if profile == "vehicle_report" && vehicle_no.is_empty() {
            "Sẵn sàng (không thấy số xe → dùng mẫu thường)".to_string()
        } else {
            "Sẵn sàng".to_string()
        };
        ("ready".to_string(), note_str, final_name)
    };

    RenamePreviewItem {
        path: path.to_string_lossy().into_owned(),
        old_name,
        new_name,
        document_no: doc_no,
        company_full,
        company_short,
        vehicle_no,
        customer_sample_code,
        status,
        note,
    }
}

pub fn scan_rename_folder(
    folder: &str,
    profile: &str,
    custom_template: &str,
    custom_remove: &[String],
) -> Value {
    let dir = Path::new(folder.trim());
    if !dir.is_dir() {
        return json!({ "ok": false, "error": format!("Thư mục không tồn tại: {}", folder) });
    }
    let mut pdfs: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                    if ext.eq_ignore_ascii_case("pdf") {
                        pdfs.push(p);
                    }
                }
            }
        }
    }
    pdfs.sort();

    let items: Vec<RenamePreviewItem> = pdfs
        .par_iter()
        .map(|p| parse_pdf_rename_item(p, profile, custom_template, custom_remove))
        .collect();

    let ready_count = items.iter().filter(|i| i.status == "ready").count();
    json!({
        "ok": true,
        "folder": dir.to_string_lossy(),
        "total": items.len(),
        "ready": ready_count,
        "check": items.len() - ready_count,
        "items": items
    })
}

pub fn apply_renames(pairs: &[(String, String)]) -> Value {
    let mut done: Vec<(String, String)> = Vec::new();
    let mut errors: Vec<Value> = Vec::new();

    for (src_str, new_name_raw) in pairs {
        let src = PathBuf::from(src_str);
        if !src.is_file() {
            errors.push(json!({ "path": src_str, "error": "Không tìm thấy file gốc." }));
            continue;
        }
        let mut clean_name = sanitize_filename_part(new_name_raw);
        if !clean_name.to_ascii_lowercase().ends_with(".pdf") {
            clean_name.push_str(".pdf");
        }
        let Some(parent) = src.parent() else { continue };
        let mut dst = parent.join(&clean_name);
        if dst == src {
            continue;
        }
        // Avoid accidental overwrite: append (2), (3)... if target exists
        if dst.exists() {
            let stem = Path::new(&clean_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("file");
            let mut idx = 2;
            while dst.exists() && idx < 999 {
                dst = parent.join(format!("{} ({}).pdf", stem, idx));
                idx += 1;
            }
        }
        match fs::rename(&src, &dst) {
            Ok(()) => done.push((src.to_string_lossy().into_owned(), dst.to_string_lossy().into_owned())),
            Err(e) => errors.push(json!({ "path": src_str, "error": e.to_string() })),
        }
    }

    if !done.is_empty() {
        *undo_store().lock() = done.clone();
    }

    json!({
        "ok": !done.is_empty() || errors.is_empty(),
        "renamed": done.len(),
        "errors": errors,
        "canUndo": !done.is_empty()
    })
}

pub fn undo_last_renames() -> Value {
    let list = {
        let mut guard = undo_store().lock();
        std::mem::take(&mut *guard)
    };
    if list.is_empty() {
        return json!({ "ok": false, "error": "Không có lần đổi tên gần nhất nào để hoàn tác." });
    }
    let mut restored = 0usize;
    let mut errors = Vec::new();
    for (orig, renamed) in list.into_iter().rev() {
        let dst = PathBuf::from(&orig);
        let src = PathBuf::from(&renamed);
        if src.is_file() && !dst.exists() {
            match fs::rename(&src, &dst) {
                Ok(()) => restored += 1,
                Err(e) => errors.push(format!("{}: {}", renamed, e)),
            }
        }
    }
    json!({ "ok": true, "restored": restored, "errors": errors })
}
