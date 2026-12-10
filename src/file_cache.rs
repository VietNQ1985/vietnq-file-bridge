use crate::config;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

const MAX_CACHE_FILE_BYTES: u64 = 18 * 1024 * 1024;
const MAX_TOTAL_CACHE_BYTES: u64 = 300 * 1024 * 1024;

static PREFETCH_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn inflight() -> &'static Mutex<HashSet<String>> {
    PREFETCH_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn cache_dir() -> PathBuf {
    let dir = config::base_dir().join("file_cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cache_key(actual_path: &Path, size: u64, mtime_secs: u64) -> String {
    let sig = format!(
        "{}|{}|{}",
        actual_path.to_string_lossy().to_lowercase(),
        size,
        mtime_secs
    );
    let hash = Sha256::digest(sig.as_bytes());
    let mut s = String::with_capacity(20);
    for b in &hash[..10] {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn file_sig(actual_path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(actual_path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(u64::MAX as u128) as u64)
        .unwrap_or(0);
    Some((meta.len(), mtime))
}

/// Returns local cached copy path if cached (or caches it on first read if <= 18MB).
/// On VPN mapped drives (Y:\ / Z:\), subsequent reads complete in ~2-5ms from local SSD!
pub fn get_or_cache(actual_path: &Path) -> (PathBuf, bool) {
    let Some((size, mtime)) = file_sig(actual_path) else {
        return (actual_path.to_path_buf(), false);
    };
    if size == 0 || size > MAX_CACHE_FILE_BYTES {
        return (actual_path.to_path_buf(), false);
    }

    let key = cache_key(actual_path, size, mtime);
    let ext = actual_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    let dst = cache_dir().join(format!("{}.{}", key, ext));

    if let Ok(m) = fs::metadata(&dst) {
        if m.len() == size {
            return (dst, true);
        }
    }

    let tmp = cache_dir().join(format!("{}.{}.tmp", key, uuid::Uuid::new_v4()));
    if fs::copy(actual_path, &tmp).is_ok() {
        if fs::rename(&tmp, &dst).is_ok() {
            prune_if_needed();
            return (dst, false);
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }
    let _ = fs::remove_file(&tmp);
    (actual_path.to_path_buf(), false)
}

/// Background pre-fetch of resolved files from VPN drive into local SSD cache.
pub fn prefetch_async(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for p in paths.into_iter().take(8) {
            let key_str = p.to_string_lossy().to_lowercase();
            {
                let mut set = inflight().lock();
                if !set.insert(key_str.clone()) {
                    continue;
                }
            }
            let _ = get_or_cache(&p);
            inflight().lock().remove(&key_str);
        }
    });
}

fn prune_if_needed() {
    let dir = cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, u64)> = Vec::new();
    let mut total: u64 = 0;
    for e in entries.flatten() {
        let p = e.path();
        if let Ok(m) = e.metadata() {
            if m.is_file() {
                let sz = m.len();
                let ts = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                total += sz;
                files.push((p, sz, ts));
            }
        }
    }
    if total <= MAX_TOTAL_CACHE_BYTES {
        return;
    }
    files.sort_by_key(|x| x.2);
    for (p, sz, _) in files {
        if total <= MAX_TOTAL_CACHE_BYTES * 8 / 10 {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(sz);
        }
    }
}

pub fn stats() -> (usize, f64) {
    let dir = cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return (0, 0.0);
    };
    let mut count = 0usize;
    let mut total = 0u64;
    for e in entries.flatten() {
        if let Ok(m) = e.metadata() {
            if m.is_file() {
                count += 1;
                total += m.len();
            }
        }
    }
    (count, (total as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
}

pub fn clear_all() {
    let dir = cache_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}
