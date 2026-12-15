

use serde::Serialize;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND};
use windows::Win32::Storage::FileSystem::{

    WIN32_FIND_DATAW,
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

pub fn list_files_fast(dir: &Path, recursive: bool) -> Vec<ListedFile> {
    crate::folder_scan::list_sync(dir, recursive)
}

pub fn fast_path_exists(p: &Path) -> bool {
    if let Some(server) = crate::rustyfiles::netprobe::server_of(p) {
        if !crate::rustyfiles::netprobe::answers(&server) {
            return false;
        }
    }
    p.exists()
}

pub fn fast_path_is_file(p: &Path) -> bool {
    if let Some(server) = crate::rustyfiles::netprobe::server_of(p) {
        if !crate::rustyfiles::netprobe::answers(&server) {
            return false;
        }
    }
    p.is_file()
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
            if !target.is_empty() && fast_path_exists(Path::new(&target)) {
                return Some(target);
            }

            // Fallback 1: SLGP_RAWPATH (4)
            buf.fill(0);
            let _ = link.GetPath(&mut buf, &mut fd, 4);
            let raw = from_wide_slice(&buf);
            if !raw.is_empty() && fast_path_exists(Path::new(&raw)) {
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
                if fast_path_exists(Path::new(&remapped)) {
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
                        if fast_path_exists(Path::new(&remapped2)) {
                            return Some(remapped2);
                        }
                    }
                }
            }

            // Fallback 4: Silent Shell Resolve (SLR_NO_UI=1 | SLR_NOUPDATE=8 | SLR_NOSEARCH=16 | SLR_NOTRACK=32)
            let net_silent = !candidate.is_empty()
                && crate::rustyfiles::netprobe::server_of(Path::new(&candidate))
                    .is_some_and(|srv| !crate::rustyfiles::netprobe::answers(&srv));
            if !net_silent && link.Resolve(HWND::default(), 1 | 8 | 16 | 32).is_ok() {
                buf.fill(0);
                let _ = link.GetPath(&mut buf, &mut fd, 0);
                let resolved = from_wide_slice(&buf);
                if !resolved.is_empty() && fast_path_exists(Path::new(&resolved)) {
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
    if path_str.to_ascii_lowercase().ends_with(".lnk") && fast_path_exists(&p) {
        let target = resolve_lnk_target(&p);
        if !target.is_empty() && fast_path_exists(Path::new(&target)) {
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

// The HTTP server runs in the background. Give the picker the initiating
// browser window as owner, and activate the actual dialog once it is created.
// Do not keep it topmost or steal focus again when the user navigates folders.
#[windows::core::implement(windows::Win32::UI::Shell::IFileDialogEvents)]
struct PickerEvents {
    activated: std::sync::atomic::AtomicBool,
}

impl PickerEvents {
    fn activate_once(&self, dialog: Option<&windows::Win32::UI::Shell::IFileDialog>) {
        use std::sync::atomic::Ordering;
        use windows::Win32::System::Ole::IOleWindow;
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetForegroundWindow,
            SetWindowPos, ShowWindow, HWND_TOP, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE,
        };
        if self.activated.load(Ordering::Relaxed) { return; }
        let Some(dialog) = dialog else { return; };
        unsafe {
            let Ok(window) = dialog.cast::<IOleWindow>().and_then(|window| window.GetWindow()) else { return; };
            if window.0.is_null() || self.activated.swap(true, Ordering::Relaxed) { return; }
            if IsIconic(window).as_bool() { let _ = ShowWindow(window, SW_RESTORE); }
            let _ = SetWindowPos(window, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
            if !SetForegroundWindow(window).as_bool() {
                // Temporarily share the foreground input queue for this activation.
                // Detach immediately; never attach for the lifetime of the modal dialog.
                let current = GetCurrentThreadId();
                let foreground = GetWindowThreadProcessId(GetForegroundWindow(), None);
                let attached = foreground != 0 && foreground != current
                    && AttachThreadInput(current, foreground, true).as_bool();
                let _ = SetForegroundWindow(window);
                if attached { let _ = AttachThreadInput(current, foreground, false); }
            }
        }
    }
}

#[allow(non_snake_case)]
impl windows::Win32::UI::Shell::IFileDialogEvents_Impl for PickerEvents_Impl {
    fn OnFileOk(&self, _: Option<&windows::Win32::UI::Shell::IFileDialog>) -> windows::core::Result<()> { Ok(()) }
    fn OnFolderChanging(&self, _: Option<&windows::Win32::UI::Shell::IFileDialog>, _: Option<&windows::Win32::UI::Shell::IShellItem>) -> windows::core::Result<()> { Ok(()) }
    fn OnFolderChange(&self, dialog: Option<&windows::Win32::UI::Shell::IFileDialog>) -> windows::core::Result<()> { self.activate_once(dialog); Ok(()) }
    fn OnSelectionChange(&self, dialog: Option<&windows::Win32::UI::Shell::IFileDialog>) -> windows::core::Result<()> { self.activate_once(dialog); Ok(()) }
    fn OnShareViolation(&self, _: Option<&windows::Win32::UI::Shell::IFileDialog>, _: Option<&windows::Win32::UI::Shell::IShellItem>) -> windows::core::Result<windows::Win32::UI::Shell::FDE_SHAREVIOLATION_RESPONSE> { Ok(windows::Win32::UI::Shell::FDESVR_DEFAULT) }
    fn OnTypeChange(&self, _: Option<&windows::Win32::UI::Shell::IFileDialog>) -> windows::core::Result<()> { Ok(()) }
    fn OnOverwrite(&self, _: Option<&windows::Win32::UI::Shell::IFileDialog>, _: Option<&windows::Win32::UI::Shell::IShellItem>) -> windows::core::Result<windows::Win32::UI::Shell::FDE_OVERWRITE_RESPONSE> { Ok(windows::Win32::UI::Shell::FDEOR_DEFAULT) }
}

fn show_picker(dialog: &IFileOpenDialog, owner: usize) -> windows::core::Result<()> {
    let events: windows::Win32::UI::Shell::IFileDialogEvents = PickerEvents {
        activated: std::sync::atomic::AtomicBool::new(false),
    }.into();
    unsafe {
        let cookie = dialog.Advise(&events).ok();
        let result = dialog.Show(HWND(owner as *mut _));
        if let Some(cookie) = cookie { let _ = dialog.Unadvise(cookie); }
        result
    }
}

static PICKER_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

pub fn browse_dialog(pick_folder: bool) -> String {
    let _guard = PICKER_LOCK.lock();
    let owner = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as usize };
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
            if show_picker(&dlg, owner).is_err() {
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

/// Only the user can choose the local destination. The web UI supplies a suggested filename, not a path.
pub fn save_ocr_pdf(name: String, bytes: Vec<u8>) -> Result<Option<String>, String> {
    let _guard = PICKER_LOCK.try_lock().ok_or("Đang có hộp chọn file mở. Đóng hộp đó rồi thử lại.")?;
    let owner = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as usize };
    std::thread::spawn(move || unsafe {
        use windows::Win32::UI::Shell::{FileSaveDialog, IFileSaveDialog, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_STRICTFILETYPES};
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        use std::io::Write;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()
            .map_err(|e| format!("Không mở được hộp lưu PDF: {e}"))?;
        let selected = (|| -> windows::core::Result<Option<std::path::PathBuf>> {
            let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST | FOS_STRICTFILETYPES)?;
            dialog.SetClientGuid(&windows::core::GUID::from_u128(0x4a8d4425_52dc_4877_a571_42a44b1e1003))?;
            let title = to_wide("Lưu PDF giữ bố cục");
            let label = to_wide("PDF (*.pdf)");
            let pattern = to_wide("*.pdf");
            let ext = to_wide("pdf");
            let suggested = to_wide(&name);
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
            dialog.SetDefaultExtension(PCWSTR(ext.as_ptr()))?;
            dialog.SetFileName(PCWSTR(suggested.as_ptr()))?;
            let events: windows::Win32::UI::Shell::IFileDialogEvents = PickerEvents {
                activated: std::sync::atomic::AtomicBool::new(false),
            }.into();
            let cookie = dialog.Advise(&events).ok();
            let shown = dialog.Show(HWND(owner as *mut _));
            if let Some(cookie) = cookie { let _ = dialog.Unadvise(cookie); }
            if let Err(error) = shown {
                if error.code().0 == 0x800704c7u32 as i32 { return Ok(None); }
                return Err(error);
            }
            let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let name = raw.to_string();
            windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as *const _));
            Ok(Some(std::path::PathBuf::from(name?)))
        })();
        CoUninitialize();
        let Some(path) = selected.map_err(|e| format!("Không mở được hộp lưu PDF: {e}"))? else { return Ok(None); };
        if !path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("pdf")) {
            return Err("Tên file lưu phải có đuôi .pdf.".into());
        }
        // Write beside the final file and replace only after a successful, flushed write.
        let tmp = path.with_file_name(format!(".tentamus-ocr-{}.tmp", uuid::Uuid::new_v4()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)
            .map_err(|e| format!("Không ghi được vào thư mục đã chọn: {e}"))?;
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        if let Err(error) = result.and_then(|_| std::fs::rename(&tmp, &path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("Không lưu được PDF. Kiểm tra quyền ghi hoặc đóng file đang mở: {error}"));
        }
        Ok(Some(path.to_string_lossy().into_owned()))
    }).join().unwrap_or_else(|_| Err("Không hoàn tất được việc lưu PDF.".into()))
}

pub fn browse_pdf_files() -> Result<Vec<String>,String> {
    browse_document_files(false)
}
pub fn browse_excel_files() -> Vec<String> {
    browse_document_files(true).unwrap_or_default()
}
fn browse_document_files(excel: bool) -> Result<Vec<String>,String> {
    let _guard = PICKER_LOCK.try_lock().ok_or("Đã có hộp chọn file/thư mục đang mở. Hoàn tất hoặc hủy hộp đó trước.")?;
    let owner = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as usize };
    std::thread::spawn(move || unsafe {
        use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT,FOS_FILEMUSTEXIST,FOS_STRICTFILETYPES};
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        CoInitializeEx(None,COINIT_APARTMENTTHREADED).ok().map_err(|e|e.to_string())?;
        let result=(|| -> windows::core::Result<Vec<String>> {
            let dialog:IFileOpenDialog=CoCreateInstance(&FileOpenDialog,None,CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()?|FOS_FORCEFILESYSTEM|FOS_ALLOWMULTISELECT|FOS_FILEMUSTEXIST|FOS_STRICTFILETYPES)?;
            // PDF and Excel remember their own folder instead of inheriting an unrelated network folder picker.
            let context=windows::core::GUID::from_u128(if excel{0x4a8d4425_52dc_4877_a571_42a44b1e1001}else{0x4a8d4425_52dc_4877_a571_42a44b1e1002});
            dialog.SetClientGuid(&context)?;
            let title=to_wide(if excel{"Chọn workbook Excel (Ctrl / Shift để chọn nhiều)"}else{"Chọn nhiều PDF · Ctrl / Shift để chọn file"});
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            let label=to_wide(if excel{"Excel (*.xlsx)"}else{"PDF (*.pdf)"});
            let pattern=to_wide(if excel{"*.xlsx"}else{"*.pdf"});
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC{pszName:PCWSTR(label.as_ptr()),pszSpec:PCWSTR(pattern.as_ptr())}])?;
            show_picker(&dialog,owner)?;
            let items=dialog.GetResults()?;
            let mut paths=Vec::with_capacity(items.GetCount()? as usize);
            for index in 0..items.GetCount()?{
                let raw=items.GetItemAt(index)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let name=raw.to_string();
                windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as *const _));
                paths.push(name?);
            }
            Ok(paths)
        })();
        CoUninitialize();
        match result{
            Ok(paths)=>Ok(paths),
            Err(error) if error.code().0 as u32==0x800704c7=>Ok(Vec::new()),
            Err(error)=>Err(format!("Không mở/đọc được hộp chọn file: {error}")),
        }
    }).join().map_err(|_|"Hộp chọn file kết thúc bất thường.".to_owned())?
}


pub fn is_autostart_enabled() -> bool {
    unsafe {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val = to_wide("Tentamus Lab Assistant");
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut sz = 0u32;
        let legacy = to_wide("VietNQFileBridge");
        let exists = RegQueryValueExW(hkey, PCWSTR(val.as_ptr()), None, None, None, Some(&mut sz)).is_ok() || RegQueryValueExW(hkey, PCWSTR(legacy.as_ptr()), None, None, None, Some(&mut sz)).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart(enable: bool) {
    unsafe {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val = to_wide("Tentamus Lab Assistant");
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let data = to_wide(&format!("\"{}\" --background", exe.display()));
                let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
                let _ = RegSetValueExW(hkey, PCWSTR(val.as_ptr()), 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val.as_ptr()));
        }
        let legacy = to_wide("VietNQFileBridge");
        let _ = RegDeleteValueW(hkey, PCWSTR(legacy.as_ptr()));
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
