use lopdf::{Bookmark, Document, Object, ObjectId};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static RENAME_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn rename_lock() -> &'static Mutex<()> {
    RENAME_LOCK.get_or_init(|| Mutex::new(()))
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

fn undo_path() -> PathBuf {
    #[cfg(test)] { Path::new(env!("CARGO_MANIFEST_DIR")).join("target/native/rename_undo_test.json") }
    #[cfg(not(test))] { crate::config::base_dir().join("rename_undo.json") }
}

fn read_undo() -> Result<Vec<(String, String)>, String> {
    let path = undo_path();
    if !path.exists() { return Ok(Vec::new()); }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn write_undo(records: &[(String, String)]) -> Result<(), String> {
    use std::io::Write;
    let path = undo_path();
    let tmp = path.with_extension("json.tmp");
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(records)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() { let _ = fs::remove_file(tmp); }
    result.map_err(|e| format!("Không lưu được nhật ký hoàn tác: {}", e))
}

fn move_without_overwrite(src: &Path, dst: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::MoveFileW};
    let src: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe { MoveFileW(PCWSTR(src.as_ptr()), PCWSTR(dst.as_ptr())) }.map_err(|e| e.to_string())
}

pub fn rename_undo_status() -> Value {
    let _guard = rename_lock().lock();
    match read_undo() {
        Ok(list) => json!({"ok": true, "canUndo": !list.is_empty()}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

pub fn apply_renames(pairs: &[(String, String)]) -> Value {
    let _guard = rename_lock().lock();
    let previous = match read_undo() {
        Ok(list) => list,
        Err(error) => return json!({"ok": false, "error": error}),
    };
    let mut done = Vec::new();
    let mut errors = Vec::new();
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (source, raw_name) in pairs {
        let result = (|| -> Result<Option<(String, String)>, String> {
            let src = PathBuf::from(source).canonicalize().map_err(|e| e.to_string())?;
            if !src.is_file() || !src.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
                return Err("File gốc phải là PDF.".into());
            }
            if !seen.insert(src.to_string_lossy().to_lowercase()) { return Err("File gốc bị chọn trùng.".into()); }
            let mut name = raw_name.trim().to_string();
            if name.is_empty() || name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)) || name.ends_with(['.', ' ']) {
                return Err("Tên file mới không hợp lệ.".into());
            }
            if !name.to_ascii_lowercase().ends_with(".pdf") { name.push_str(".pdf"); }
            if Path::new(&name).file_stem().unwrap_or_default().to_string_lossy().trim().is_empty() {
                return Err("Tên file mới không được để trống.".into());
            }
            let dst = src.parent().ok_or("Không xác định được thư mục gốc.")?.join(name);
            if dst == src { return Ok(None); }
            // Log before moving. A process interruption still leaves a recovery record.
            let record = (src.to_string_lossy().into_owned(), dst.to_string_lossy().into_owned());
            let mut journal = done.clone();
            journal.push(record.clone());
            write_undo(&journal)?;
            if let Err(error) = move_without_overwrite(&src, &dst) {
                write_undo(if done.is_empty() { &previous } else { &done })?;
                return Err(error);
            }
            Ok(Some(record))
        })();
        match result {
            Ok(Some(record)) => {
                results.push(json!({"path": source, "newPath": record.1}));
                done.push(record);
            }
            Ok(None) => {},
            Err(error) => errors.push(json!({"path": source, "error": error})),
        }
    }
    json!({"ok": errors.is_empty() || !done.is_empty(), "renamed": done.len(), "results": results,
           "errors": errors, "canUndo": !done.is_empty() || !previous.is_empty()})
}

pub fn undo_last_renames() -> Value {
    let _guard = rename_lock().lock();
    let list = match read_undo() {
        Ok(list) => list,
        Err(error) => return json!({"ok": false, "error": error}),
    };
    if list.is_empty() { return json!({"ok": false, "error": "Không có lần đổi tên nào để hoàn tác."}); }
    let mut restored = 0;
    let mut remaining = Vec::new();
    let mut errors = Vec::new();
    let mut results = Vec::new();
    for (original, renamed) in list.into_iter().rev() {
        let src = Path::new(&renamed);
        let dst = Path::new(&original);
        if !src.exists() && dst.is_file() { results.push(json!({"path":renamed,"newPath":original}));continue; } // already restored, or never moved
        match move_without_overwrite(src, dst) {
            Ok(()) => {restored += 1;results.push(json!({"path":renamed,"newPath":original}));},
            Err(error) => {
                errors.push(json!({"path": renamed, "error": error}));
                remaining.push((original, renamed));
            }
        }
    }
    remaining.reverse();
    if let Err(error) = write_undo(&remaining) { return json!({"ok": false, "restored": restored, "results":results,"error": error}); }
    json!({"ok": errors.is_empty(), "restored": restored, "results":results,"errors": errors, "canUndo": !remaining.is_empty()})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persisted_rename_and_undo_never_overwrite() {
        let directory=Path::new(env!("CARGO_MANIFEST_DIR")).join("target/native").join(format!("rename-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let original=directory.join("báo cáo.pdf");let renamed=directory.join("renamed.pdf");let occupied=directory.join("occupied.pdf");
        fs::write(&original,b"original contents").unwrap();fs::write(&occupied,b"other file").unwrap();
        let failure=apply_renames(&[(original.to_string_lossy().into_owned(),"occupied.pdf".into())]);assert_eq!(failure["renamed"],0);assert_eq!(fs::read(&occupied).unwrap(),b"other file");
        let result=apply_renames(&[(original.to_string_lossy().into_owned(),"renamed.pdf".into())]);assert_eq!(result["renamed"],1);assert!(!original.exists());assert!(renamed.is_file());assert_eq!(read_undo().unwrap().len(),1);
        fs::write(&original,b"new original").unwrap();let blocked=undo_last_renames();assert_eq!(blocked["restored"],0);assert_eq!(blocked["canUndo"],true);assert_eq!(fs::read(&original).unwrap(),b"new original");
        fs::remove_file(&original).unwrap();let undone=undo_last_renames();assert_eq!(undone["restored"],1);assert_eq!(undone["canUndo"],false);assert_eq!(fs::read(&original).unwrap(),b"original contents");
        assert_eq!(undone["results"][0]["path"],result["results"][0]["newPath"]);assert_eq!(undone["results"][0]["newPath"],original.canonicalize().unwrap().to_string_lossy().as_ref());assert_eq!(blocked["results"],json!([]));
        for file in [original,occupied] {fs::remove_file(file).unwrap();}fs::remove_dir(directory).unwrap();let _=fs::remove_file(undo_path());
    }
}
