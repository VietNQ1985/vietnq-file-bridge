use crate::{
    rustyfiles::{self, Entry},
    scan_jobs::{Job, Jobs},
    scan_task::Cancellation,
    win_fs::{self, ListedFile},
};
use chrono::{DateTime, Local};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};
static JOBS: OnceLock<Jobs> = OnceLock::new();
pub fn has_active() -> bool { jobs().has_active() }
fn jobs() -> &'static Jobs {
    JOBS.get_or_init(Jobs::default)
}

/// One enumerator for Arito and PDF discovery. Reparse directories are not followed.
pub fn walk(
    root: &Path,
    recursive: bool,
    token: &Cancellation,
    on_batch: &mut dyn FnMut(Vec<(PathBuf, Entry)>),
) -> Result<(), String> {
    let _io = token.io_guard();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        token.check()?;
        let mut directories = vec![];
        rustyfiles::listing::list_dir(&directory, 128, &|| token.is_cancelled(), &mut |batch| {
            let mut files = vec![];
            for entry in batch {
                let path = directory.join(&entry.name);
                if entry.is_dir() {
                    if recursive && entry.attrs & rustyfiles::attrs::REPARSE_POINT == 0 {
                        directories.push(path);
                    }
                } else {
                    files.push((path, entry));
                }
            }
            if !files.is_empty() && !token.is_cancelled() {
                on_batch(files);
            }
        })
        .map_err(|error| format!("{}: {error}", directory.display()))?;
        token.check()?;
        directories.sort_by_key(|p| std::cmp::Reverse(p.to_string_lossy().to_lowercase()));
        stack.extend(directories);
    }
    Ok(())
}
fn listed(path: &Path, e: &Entry) -> ListedFile {
    let is_lnk = e.name.to_ascii_lowercase().ends_with(".lnk");
    ListedFile {
        name: e.name.clone(),
        path: path.to_string_lossy().into_owned(),
        kind: "File".into(),
        modified: DateTime::from_timestamp_millis(e.modified_ms)
            .map(|dt| {
                dt.with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "—".into()),
        size_kb: ((e.size as f64 / 1024.0) * 10.0).round() / 10.0,
        is_lnk,
        resolved_path: String::new(),
        resolved_name: e.name.clone(),
    }
}
fn resolve(item: &mut ListedFile, token: &Cancellation) {
    if item.is_lnk && !token.is_cancelled() {
        let _io = token.io_guard();
        item.resolved_path = win_fs::resolve_lnk_target(Path::new(&item.path));
        if !item.resolved_path.is_empty() {
            item.resolved_name = Path::new(&item.resolved_path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
    }
}
pub fn list_sync(root: &Path, recursive: bool) -> Vec<ListedFile> {
    let token = Cancellation::default();
    let mut items = vec![];
    let _ = walk(root, recursive, &token, &mut |batch| {
        items.extend(
            batch
                .into_iter()
                .filter(|(_, e)| !e.name.starts_with("~$"))
                .map(|(p, e)| listed(&p, &e)),
        )
    });
    items.par_iter_mut().for_each(|item| resolve(item, &token));
    sort(&mut items);
    items
}
fn sort(items: &mut [ListedFile]) {
    items.sort_by_cached_key(|i| {
        (
            Path::new(&i.path)
                .parent()
                .unwrap_or(Path::new(""))
                .to_string_lossy()
                .to_lowercase(),
            i.name.to_lowercase(),
        )
    });
}
pub fn start(body: Value) -> Value {
    let mut template = body["templateFolder"]
        .as_str()
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .to_string();
    if template.is_empty() {
        template = crate::config::get_template_folder();
    }
    let code = body["code"].as_str().unwrap_or("").trim();
    if template.is_empty() || code.is_empty() {
        return json!({"ok":false,"error":"Chưa chọn folder mẫu hoặc mã mẫu."});
    }
    // A code names one sample folder, never an absolute path or parent traversal.
    if Path::new(code).components().count() != 1
        || matches!(code, "." | "..")
        || code.contains(['\\', '/', ':'])
    {
        return json!({"ok":false,"error":"Mã folder không hợp lệ."});
    }
    let template_path = match std::path::absolute(template.trim_end_matches(['\\', '/'])) {
        Ok(path) => path,
        Err(error) => return json!({"ok":false,"error":error.to_string()}),
    };
    let template = template_path.as_path();
    let Some(root) = template.parent().and_then(Path::parent) else {
        return json!({"ok":false,"error":"Folder mẫu cần dạng Root\\MãMẫu\\SubFolder."});
    };
    let main = root.join(code);
    let recursive = body["all"].as_bool().unwrap_or(false);
    let target = if recursive {
        main.clone()
    } else {
        main.join(template.file_name().unwrap_or_default())
    };
    let job = match jobs().begin(&body) {
        Ok(job) => job,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    let id = job.id.clone();
    crate::app_log::event("INFO","folder_scan_started",json!({"jobId":id,"recursive":recursive}));
    let main_text = main.to_string_lossy().into_owned();
    let target_text = target.to_string_lossy().into_owned();
    std::thread::spawn(move || {
        let started=std::time::Instant::now();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(&job, &target, recursive)
        }))
        .unwrap_or_else(|_| Err("Không xử lý được lượt quét folder.".into()));
        crate::app_log::event(if result.is_err() && !job.token.is_cancelled(){"ERROR"}else{"INFO"},"folder_scan_finished",json!({"jobId":job.id,"cancelled":job.token.is_cancelled(),"count":result.as_ref().map_or(0,Vec::len),"elapsedMs":started.elapsed().as_millis(),"error":result.as_ref().err()}));
        job.finish(match result {
            Ok(items) => json!({"ok":true,"items":items}),
            Err(error) => json!({"ok":false,"cancelled":job.token.is_cancelled(),"error":error}),
        });
    });
    json!({"ok":true,"jobId":id,"mainFolder":main_text,"targetDir":target_text})
}
fn run(job: &Arc<Job>, root: &Path, recursive: bool) -> Result<Vec<ListedFile>, String> {
    let mut items = vec![];
    walk(root, recursive, &job.token, &mut |batch| {
        let batch: Vec<_> = batch
            .into_iter()
            .filter(|(_, e)| !e.name.starts_with("~$"))
            .map(|(p, e)| listed(&p, &e))
            .collect();
        if !batch.is_empty() {
            job.event(json!({"kind":"append","items":batch}));
            items.extend(batch);
        }
        job.progress(json!({"completed":items.len(),"total":items.len(),"label":format!("Đã tìm thấy {} file…",items.len())}));
    })?;
    job.token.check()?;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .map_err(|e| e.to_string())?;
    pool.install(|| {
        items.par_iter_mut().for_each(|item| {
            if item.is_lnk && !job.token.is_cancelled() {
                resolve(item, &job.token);
                job.event(json!({"kind":"patch","item":item}));
            }
        })
    });
    job.token.check()?;
    sort(&mut items);
    // Prefetch starts after discovery, never adds a per-file network stat to listing.
    crate::file_cache::prefetch_async(
        items
            .iter()
            .take(8)
            .map(|i| {
                PathBuf::from(if i.resolved_path.is_empty() {
                    &i.path
                } else {
                    &i.resolved_path
                })
            })
            .collect(),
    );
    Ok(items)
}
pub fn status(id: &str, cursor: Option<usize>) -> Value {
    jobs().status(id, cursor)
}
pub fn cancel(body: &Value) -> Value {
    jobs().cancel(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batches_cancel_and_do_not_follow_junctions() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("listing-kiểm-thử-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for i in 0..350 {
            std::fs::write(root.join(format!("{i:04}.pdf")), b"fixture").unwrap();
        }
        std::fs::write(root.join("sub/nested.PDF"), b"fixture").unwrap();
        let junction = root.join("sub").join("back-to-root");
        let made = std::process::Command::new("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&junction)
            .arg(&root)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "junction fixture failed: stdout={} stderr={}", String::from_utf8_lossy(&made.stdout), String::from_utf8_lossy(&made.stderr)
        );
        let token = Cancellation::default();
        let mut count = 0;
        let mut batches = 0;
        walk(&root, true, &token, &mut |b| {
            batches += 1;
            count += b.len();
        })
        .unwrap();
        assert_eq!(count, 351);
        assert!(batches > 2);
        let token = Cancellation::default();
        let mut partial = 0;
        let result = walk(&root, true, &token, &mut |batch| {
            partial += batch.len();
            token.cancel();
        });
        assert!(result.is_err());
        assert!(partial > 0 && partial < 351);
        // Remove only this test's individually named files (no recursive shell deletion).
        for i in 0..350 {
            std::fs::remove_file(root.join(format!("{i:04}.pdf"))).unwrap();
        }
        std::fs::remove_dir(junction).unwrap();
        std::fs::remove_file(root.join("sub/nested.PDF")).unwrap();
        std::fs::remove_dir(root.join("sub")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
