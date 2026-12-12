use std::path::Path;

use super::{attrs, Entry, EntryKind};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES,
    ERROR_PATH_NOT_FOUND,
};
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
};

use super::wide::{from_wide, long_path};
fn filetime_to_unix_ms(ft: u64) -> i64 {
    if ft == 0 {
        0
    } else {
        (ft / 10_000) as i64 - 11_644_473_600_000
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error("Klasör bulunamadı")]
    NotFound,
    #[error("Erişim reddedildi")]
    AccessDenied,
    #[error("Geçersiz klasör adı")]
    InvalidName,
    #[error("Sürücü hazır değil")]
    NotReady,
    #[error("Ağ yolu bulunamadı")]
    NetworkPath,
    /// The share's server did not answer the quick question of [`crate::netprobe`] (asleep, off or gone).
    #[error("Sunucu cevap vermiyor")]
    ServerSilent,
    #[error("Listeleme hatası (kod {0})")]
    Os(u32),
    #[error("İptal edildi")]
    Cancelled,
}

/// Enumerates `dir` with the fastest Win32 path (basic info, large fetch) and streams entries
/// to `on_batch` in chunks so the UI can show the first items immediately.
///
/// `cancelled` is polled between batches; return early when the user navigated away.
pub fn list_dir(
    dir: &Path,
    batch_size: usize,
    cancelled: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Entry>),
) -> Result<usize, ListError> {
    if cancelled() {
        return Err(ListError::Cancelled);
    }
    // a sleeping or switched-off server: said in two seconds, not after Windows' own SMB timeout (21 s and more)
    if super::localized::is_network(dir)
        && super::netprobe::server_of(dir).is_some_and(|s| !super::netprobe::answers(&s))
    {
        return Err(ListError::ServerSilent);
    }
    if cancelled() {
        return Err(ListError::Cancelled);
    }
    let mut pattern = long_path(dir);
    pattern.pop(); // NUL
    if pattern.last() != Some(&(b'\\' as u16)) {
        pattern.push(b'\\' as u16);
    }
    pattern.push(b'*' as u16);
    pattern.push(0);

    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut _,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let handle = match handle {
        Ok(h) => h,
        Err(_) => {
            let err = unsafe { GetLastError() };
            return Err(match err {
                ERROR_FILE_NOT_FOUND => return Ok(0), // empty root
                ERROR_PATH_NOT_FOUND => ListError::NotFound,
                ERROR_ACCESS_DENIED => ListError::AccessDenied,
                // ERROR_INVALID_NAME / ERROR_DIRECTORY / ERROR_BAD_PATHNAME
                e if matches!(e.0, 123 | 267 | 161) => ListError::InvalidName,
                // ERROR_NOT_READY (empty card reader, ejected disc) / ERROR_DEV_NOT_EXIST
                e if matches!(e.0, 21 | 55) => ListError::NotReady,
                // ERROR_BAD_NETPATH / ERROR_BAD_NET_NAME / ERROR_NETWORK_UNREACHABLE / ERROR_LOGON_FAILURE…
                e if matches!(e.0, 53 | 67 | 1231 | 1222 | 64) => ListError::NetworkPath,
                e => ListError::Os(e.0),
            });
        }
    };

    struct SearchHandle(windows::Win32::Foundation::HANDLE);
    impl Drop for SearchHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = FindClose(self.0);
            }
        }
    }
    let _handle = SearchHandle(handle);
    let batch_size = batch_size.clamp(1, 4096);
    let mut total = 0usize;
    let mut batch = Vec::with_capacity(batch_size);
    let mut flushed = Instant::now();
    let result = loop {
        if cancelled() {
            break Err(ListError::Cancelled);
        }
        if let Some(e) = to_entry(&data) {
            batch.push(e);
            if batch.len()
                >= if total == 0 {
                    batch_size.min(32)
                } else {
                    batch_size
                }
                || flushed.elapsed() >= Duration::from_millis(40)
            {
                total += batch.len();
                on_batch(std::mem::replace(
                    &mut batch,
                    Vec::with_capacity(batch_size.min(4096)),
                ));
                flushed = Instant::now();
                if cancelled() {
                    break Err(ListError::Cancelled);
                }
            }
        }
        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            let err = unsafe { GetLastError() };
            if err == ERROR_NO_MORE_FILES {
                break Ok(());
            }
            break Err(ListError::Os(err.0));
        }
    };
    if !batch.is_empty() && !cancelled() {
        total += batch.len();
        on_batch(batch);
    }
    result.map(|_| total)
}

/// The entry `name` in `dir` as [`list_dir`] would list it (the same source, the same fields):
/// `Ok(None)` when there is no such entry (deleted, renamed away), `Err` when it can't be told
/// (no access, the folder itself gone…). The name comes back as the disk spells it.
#[allow(dead_code)] // Retained upstream API for precise refreshes.
pub fn stat_entry(dir: &Path, name: &str) -> Result<Option<Entry>, ListError> {
    if name.is_empty() || name.contains(['*', '?', '\\', '/']) {
        return Err(ListError::InvalidName);
    }
    let mut pattern = long_path(&dir.join(name));
    if pattern.last() != Some(&0) {
        pattern.push(0);
    }
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut _,
            FindExSearchNameMatch,
            None,
            Default::default(),
        )
    };
    let handle = match handle {
        Ok(h) => h,
        Err(_) => {
            let err = unsafe { GetLastError() };
            return match err {
                ERROR_FILE_NOT_FOUND => Ok(None),
                ERROR_PATH_NOT_FOUND => Err(ListError::NotFound),
                ERROR_ACCESS_DENIED => Err(ListError::AccessDenied),
                e => Err(ListError::Os(e.0)),
            };
        }
    };
    unsafe {
        let _ = FindClose(handle);
    }
    Ok(to_entry(&data))
}

pub(crate) fn to_entry(d: &WIN32_FIND_DATAW) -> Option<Entry> {
    let name = from_wide(&d.cFileName);
    if name == "." || name == ".." {
        return None;
    }
    let a = d.dwFileAttributes;
    let kind = if a & attrs::DIRECTORY != 0 {
        EntryKind::Dir
    } else {
        EntryKind::File
    };
    let size = ((d.nFileSizeHigh as u64) << 32) | d.nFileSizeLow as u64;
    let ft = |f: windows::Win32::Foundation::FILETIME| {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    };
    let mut e = Entry {
        name,
        kind,
        size: if kind == EntryKind::Dir { 0 } else { size },
        created_ms: filetime_to_unix_ms(ft(d.ftCreationTime)),
        modified_ms: filetime_to_unix_ms(ft(d.ftLastWriteTime)),
        attrs: a,
        link: false,
    };
    // (the find data carries a reparse point's tag in `dwReserved0`)
    e.link = a & attrs::REPARSE_POINT != 0 && is_link_tag(d.dwReserved0);
    Some(e)
}

/// The reparse tags of a symbolic link and of a junction (or a volume mount point): the ones Explorer marks with its arrow.
fn is_link_tag(tag: u32) -> bool {
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
    matches!(tag, IO_REPARSE_TAG_MOUNT_POINT | IO_REPARSE_TAG_SYMLINK)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A junction is listed as a link; the plain folder beside it is not (issue 50). A junction needs no rights to make, unlike a
    /// symbolic link.
    #[test]
    fn a_junction_is_listed_as_a_link() {
        let dir = std::env::temp_dir().join(format!("rf-link-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("real")).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dir.join("joined"))
            .arg(dir.join("real"))
            .output()
            .is_ok_and(|o| o.status.success());
        if !made {
            let _ = std::fs::remove_dir_all(&dir);
            eprintln!("mklink /J did not run here: skipped");
            return;
        }
        let mut seen = Vec::new();
        list_dir(&dir, 100, &|| false, &mut |b| seen.extend(b)).unwrap();
        let link_of = |n: &str| seen.iter().find(|e| &*e.name == n).map(|e| e.link);
        assert_eq!(
            (link_of("joined"), link_of("real")),
            (Some(true), Some(false))
        );
        assert!(
            !is_link_tag(0x9000_601A),
            "a cloud placeholder's tag is not a link"
        );
        let _ = std::fs::remove_dir(dir.join("joined"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_temp_dir() {
        let dir = std::env::temp_dir().join(format!("rf-list-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for i in 0..250 {
            std::fs::write(dir.join(format!("f{i}.txt")), b"hello").unwrap();
        }
        let mut all = Vec::new();
        let mut batches = 0;
        let n = list_dir(&dir, 100, &|| false, &mut |b| {
            batches += 1;
            all.extend(b)
        })
        .unwrap();
        assert_eq!(n, 251);
        assert_eq!(all.len(), 251);
        assert!(batches >= 3);
        assert!(all.iter().any(|e| e.is_dir() && &*e.name == "sub"));
        assert!(all.iter().any(|e| &*e.name == "f7.txt" && e.size == 5));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_dir() {
        let r = list_dir(
            Path::new(r"C:\definitely\not\here\rf"),
            100,
            &|| false,
            &mut |_| {},
        );
        assert!(matches!(r, Err(ListError::NotFound)));
    }
}
