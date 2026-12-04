use chrono::{DateTime, Local};
use rayon::prelude::*;
use serde::Serialize;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, FILETIME, GetLastError, HWND};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic,
    FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellLinkW,
    SIGDN_FILESYSPATH, ShellExecuteW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub struct SingleInstanceGuard(windows::Win32::Foundation::HANDLE);
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn acquire_single_instance(name: &str) -> Option<SingleInstanceGuard> {
    unsafe {
        let w = to_wide(name);
        let h = CreateMutexW(None, true, PCWSTR(w.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return None;
        }
        Some(SingleInstanceGuard(h))
    }
}

fn filetime_to_local_str(ft: FILETIME) -> String {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    if ticks < 116_444_736_000_000_000 {
        return "—".to_string();
    }
    let unix_100ns = ticks - 116_444_736_000_000_000;
    let secs = (unix_100ns / 10_000_000) as i64;
    DateTime::from_timestamp(secs, 0)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct ListedFile {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub modified: String,
    #[serde(rename = "sizeKB")]
    pub size_kb: f64,
    #[serde(rename = "isLnk")]
    pub is_lnk: bool,
    #[serde(rename = "resolvedPath")]
    pub resolved_path: String,
    #[serde(rename = "resolvedName")]
    pub resolved_name: String,
}

struct RawEntry {
    name: String,
    path: PathBuf,
    modified: String,
    size_bytes: u64,
}

/// Blazing-fast Win32 directory enumeration using FindFirstFileExW + FindExInfoBasic + LARGE_FETCH
/// (same technique as rustyfiles/crates/rf-win/src/listing.rs), followed by parallel .lnk resolution via rayon.
pub fn list_files_fast(dir: &Path, recursive: bool) -> Vec<ListedFile> {
    let mut raw_entries: Vec<RawEntry> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];

    while let Some(current) = stack.pop() {
        let mut pat = current.to_string_lossy().into_owned();
        if !pat.ends_with('\\') {
            pat.push('\\');
        }
        pat.push('*');
        let wpat = to_wide(&pat);
        let mut data = WIN32_FIND_DATAW::default();

        let handle = unsafe {
            FindFirstFileExW(
                PCWSTR(wpat.as_ptr()),
                FindExInfoBasic,
                &mut data as *mut _ as *mut _,
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        let Ok(h) = handle else {
            continue;
        };

        let mut sub_dirs: Vec<PathBuf> = Vec::new();
        let mut cur_files: Vec<RawEntry> = Vec::new();

        loop {
            let name = from_wide_slice(&data.cFileName);
            if name != "." && name != ".." && !name.starts_with("~$") {
                let is_dir = (data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                let full = current.join(&name);
                if is_dir {
                    if recursive {
                        sub_dirs.push(full);
                    }
                } else {
                    let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                    cur_files.push(RawEntry {
                        name,
                        path: full,
                        modified: filetime_to_local_str(data.ftLastWriteTime),
                        size_bytes: size,
                    });
                }
            }
            let ok = unsafe { FindNextFileW(h, &mut data).is_ok() };
            if !ok {
                break;
            }
        }
        unsafe {
            let _ = FindClose(h);
        }

        cur_files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        raw_entries.extend(cur_files);

        if recursive && !sub_dirs.is_empty() {
            sub_dirs.sort_by(|a, b| b.to_string_lossy().to_lowercase().cmp(&a.to_string_lossy().to_lowercase()));
            stack.extend(sub_dirs);
        }
    }

    // Parallel .lnk resolution with rayon (massive speedup on VPN mapped drives!)
    raw_entries
        .into_par_iter()
        .map(|e| {
            let is_lnk = e.name.to_ascii_lowercase().ends_with(".lnk");
            let resolved = if is_lnk {
                resolve_lnk_target(&e.path)
            } else {
                String::new()
            };
            let resolved_name = if resolved.is_empty() {
                e.name.clone()
            } else {
                Path::new(&resolved)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| e.name.clone())
            };
            ListedFile {
                name: e.name,
                path: e.path.to_string_lossy().into_owned(),
                kind: "File".to_string(),
                modified: e.modified,
                size_kb: ((e.size_bytes as f64 / 1024.0) * 10.0).round() / 10.0,
                is_lnk,
                resolved_path: resolved,
                resolved_name,
            }
        })
        .collect()
}

/// Resolves a `.lnk` shortcut using Unicode COM IShellLinkW + IPersistFile
/// with 4-level fallback (standard GetPath, SLGP_RAWPATH, drive-letter remapping Z:\ -> Y:\, common root anchor, SLR_NO_UI).
pub fn resolve_lnk_target(lnk_path: &Path) -> String {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let res = (|| -> Option<String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            let w_lnk = to_wide(&lnk_path.to_string_lossy());
            file.Load(PCWSTR(w_lnk.as_ptr()), STGM_READ).ok()?;

            let mut buf = vec![0u16; 2048];
            let mut fd = WIN32_FIND_DATAW::default();
            let _ = link.GetPath(&mut buf, &mut fd, 0);
            let target = from_wide_slice(&buf);
            if !target.is_empty() && Path::new(&target).exists() {
                return Some(target);
            }

            // Fallback 1: SLGP_RAWPATH (4)
            buf.fill(0);
            let _ = link.GetPath(&mut buf, &mut fd, 4);
            let raw = from_wide_slice(&buf);
            if !raw.is_empty() && Path::new(&raw).exists() {
                return Some(raw);
            }

            let candidate = if !target.is_empty() { target } else { raw };
            let lnk_str = lnk_path.to_string_lossy();

            // Fallback 2: Drive-letter remap (e.g. Z:\... -> Y:\... matching the drive of the .lnk)
            if candidate.len() >= 3
                && candidate.as_bytes()[1] == b':'
                && lnk_str.len() >= 3
                && lnk_str.as_bytes()[1] == b':'
            {
                let remapped = format!("{}{}", &lnk_str[..2], &candidate[2..]);
                if Path::new(&remapped).exists() {
                    return Some(remapped);
                }
            }

            // Fallback 3: Common root anchor match (e.g. \Sample Code 2026\...)
            if !candidate.is_empty() && lnk_str.len() >= 3 && lnk_str.as_bytes()[1] == b':' {
                let parts: Vec<&str> = lnk_str.split('\\').filter(|s| !s.is_empty()).collect();
                if parts.len() >= 2 {
                    let anchor = format!("\\{}\\", parts[1]).to_lowercase();
                    let cand_lower = candidate.to_lowercase();
                    if let Some(idx) = cand_lower.find(&anchor) {
                        let remapped2 = format!("{}{}", parts[0], &candidate[idx..]);
                        if Path::new(&remapped2).exists() {
                            return Some(remapped2);
                        }
                    }
                }
            }

            // Fallback 4: Silent Shell Resolve (SLR_NO_UI = 1 | SLR_NOUPDATE = 8)
            if link.Resolve(HWND::default(), 1 | 8).is_ok() {
                buf.fill(0);
                let _ = link.GetPath(&mut buf, &mut fd, 0);
                let resolved = from_wide_slice(&buf);
                if !resolved.is_empty() && Path::new(&resolved).exists() {
                    return Some(resolved);
                }
            }

            Some(candidate)
        })();
        if com_ok {
            CoUninitialize();
        }
        res.unwrap_or_default()
    }
}

pub fn resolve_actual_path(path_str: &str) -> PathBuf {
    let p = PathBuf::from(path_str.trim());
    if path_str.to_ascii_lowercase().ends_with(".lnk") && p.exists() {
        let target = resolve_lnk_target(&p);
        if !target.is_empty() && Path::new(&target).exists() {
            return PathBuf::from(target);
        }
    }
    p
}

pub fn create_lnk_shortcut(target: &Path, lnk_path: &Path) -> Result<(), String> {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let res = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
            let wt = to_wide(&target.to_string_lossy());
            link.SetPath(PCWSTR(wt.as_ptr())).map_err(|e| e.to_string())?;
            if let Some(parent) = target.parent() {
                let wp = to_wide(&parent.to_string_lossy());
                let _ = link.SetWorkingDirectory(PCWSTR(wp.as_ptr()));
            }
            let file: IPersistFile = link.cast().map_err(|e| e.to_string())?;
            let wl = to_wide(&lnk_path.to_string_lossy());
            file.Save(PCWSTR(wl.as_ptr()), false)
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

pub fn open_without_zone_warning(target_path: &str) {
    let prev = std::env::var("SEE_MASK_NOZONECHECKS").ok();
    std::env::set_var("SEE_MASK_NOZONECHECKS", "1");
    unsafe {
        let w = to_wide(target_path);
        let op = to_wide("open");
        ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
    match prev {
        Some(v) => std::env::set_var("SEE_MASK_NOZONECHECKS", v),
        None => std::env::remove_var("SEE_MASK_NOZONECHECKS"),
    }
}

pub fn open_in_explorer(target: &str) -> Result<(), String> {
    let p = Path::new(target);
    if p.is_dir() {
        Command::new("explorer.exe")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    } else if p.is_file() {
        Command::new("explorer.exe")
            .arg(format!("/select,{}", target))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err(format!("Không tồn tại đường dẫn: {}", target))
    }
}

pub fn browse_dialog(pick_folder: bool) -> String {
    std::thread::spawn(move || unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> Option<String> {
            let dlg: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let mut opts = dlg.GetOptions().ok()?;
            opts |= FOS_FORCEFILESYSTEM;
            if pick_folder {
                opts |= FOS_PICKFOLDERS;
            }
            dlg.SetOptions(opts).ok()?;
            let title = to_wide(if pick_folder {
                "Chọn thư mục"
            } else {
                "Chọn file"
            });
            let _ = dlg.SetTitle(PCWSTR(title.as_ptr()));
            if dlg.Show(HWND::default()).is_err() {
                return None;
            }
            let item = dlg.GetResult().ok()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let s = name.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(name.0 as *const _));
            s
        })();
        if com_ok {
            CoUninitialize();
        }
        result.unwrap_or_default()
    })
    .join()
    .unwrap_or_default()
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val = to_wide("VietNQFileBridge");
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut sz = 0u32;
        let exists = RegQueryValueExW(hkey, PCWSTR(val.as_ptr()), None, None, None, Some(&mut sz)).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart(enable: bool) {
    unsafe {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val = to_wide("VietNQFileBridge");
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let data = to_wide(&format!("\"{}\"", exe.display()));
                let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
                let _ = RegSetValueExW(hkey, PCWSTR(val.as_ptr()), 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val.as_ptr()));
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn copy_to_clipboard(text: &str) {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let wide = to_wide(text);
        let byte_len = wide.len() * 2;
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hmem);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, byte_len);
                let _ = GlobalUnlock(hmem);
                let _ = SetClipboardData(13, windows::Win32::Foundation::HANDLE(hmem.0)); // CF_UNICODETEXT = 13
            }
        }
        let _ = CloseClipboard();
    }
}
