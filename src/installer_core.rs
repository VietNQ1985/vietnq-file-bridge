//! Pure-Rust installer, uninstaller, and transactional rollback engine.
//! Eliminates runtime PowerShell dependency so client policies blocking `.ps1` cannot abort Setup.

use crate::version_store;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::MetadataExt,
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, GUID, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HWND, WAIT_OBJECT_0},
        Security::{
            Cryptography::{
                CertCloseStore, CertEnumCertificatesInStore, CertNameToStrW, CryptQueryObject,
                CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED, CERT_QUERY_FORMAT_FLAG_BINARY,
                CERT_QUERY_OBJECT_FILE, CERT_X500_NAME_STR, HCERTSTORE, PKCS_7_ASN_ENCODING,
                X509_ASN_ENCODING,
            },
            WinTrust::{
                WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
                WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE,
                WTD_REVOKE_NONE, WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE,
                WTD_STATEACTION_VERIFY, WTD_UI_NONE,
            },
        },
        Storage::FileSystem::{
            SetFileAttributesW, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_NORMAL, WIN32_FIND_DATAW,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Registry::{
                RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
                RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE,
                REG_OPTION_NON_VOLATILE, REG_SZ,
            },
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE,
            },
        },
        UI::Shell::{FOLDERID_Desktop, IShellLinkW, SHGetKnownFolderPath, ShellLink, KNOWN_FOLDER_FLAG},
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
const WEBVIEW2_CLIENT_ID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const WEBVIEW2_BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const UNINSTALL_REG_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant";
const INSTALL_REG_KEY: &str = r"Software\VietNQFileTool";
const RUN_REG_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const PING_URL: &str = "http://127.0.0.1:47892/api/ping";

pub const LEGACY_NATIVE_ARTIFACTS: &[&str] = &[
    "_internal",
    "__pycache__",
    "PDFRenameEngine.exe",
    "LocalPDFRenamer.exe",
    "open_local_pdf_renamer.bat",
    "bridge_worker.py",
    "extract_v13.py",
    "test_worker.py",
    "v13_engine.marshal",
    "requirements-build.txt",
];

const OBSOLETE_INSTALLER_FILES: &[&str] = &[
    "1_Chay_Cai_Dat.bat",
    "2_Cai_Extension_Chrome_Edge.bat",
    "Go_Cai_Dat.bat",
    "setup.ps1",
    "desktop_integration.ps1",
    "uninstall.ps1",
    "ensure_webview2.ps1",
    "install_native.ps1",
    "config.ini.sample",
    "HUONG_DAN_CAI_DAT.txt",
    "PDFRenamer/HUONG_DAN_WEB.txt",
    "PDFRenamer/README_V13.md",
];

#[derive(Clone, Debug)]
pub struct InstallOptions {
    pub source_dir: PathBuf,
    pub install_dir: PathBuf,
    pub previous_dir: Option<PathBuf>,
    pub log_path: PathBuf,
    pub no_launch: bool,
    pub no_integration: bool,
    pub skip_webview2: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ManifestFile {
    path: String,
    bytes: u64,
    sha256: String,
    #[serde(default = "default_true")]
    install: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct PackageManifest {
    version: String,
    #[serde(default)]
    edition: String,
    #[serde(rename = "webView2Mode", default)]
    webview2_mode: String,
    files: Vec<ManifestFile>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct InstalledReceipt {
    version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    edition: String,
    #[serde(rename = "installDirectory")]
    install_directory: String,
    files: Vec<String>,
    #[serde(rename = "extensionTargets", default)]
    extension_targets: Vec<String>,
    #[serde(rename = "desktopLauncher", default, skip_serializing_if = "Option::is_none")]
    desktop_launcher: Option<String>,
    #[serde(rename = "desktopLauncherSha256", default, skip_serializing_if = "Option::is_none")]
    desktop_launcher_sha256: Option<String>,
}

pub struct SetupLogger {
    log_path: PathBuf,
}

impl SetupLogger {
    pub fn new(log_path: &Path) -> Result<Self> {
        if let Some(parent) = log_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Cannot create log folder: {}", parent.display()))?;
        }
        Ok(Self {
            log_path: log_path.to_path_buf(),
        })
    }

    pub fn line(&self, message: &str) {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let full = format!("{stamp} {message}");
        println!("{full}");
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.log_path) {
            let _ = writeln!(f, "{full}");
        }
    }

    pub fn path(&self) -> &Path {
        &self.log_path
    }
}

pub fn default_log_path() -> PathBuf {
    let base = local_app_data().unwrap_or_else(std::env::temp_dir);
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    base.join("VietNQFileTool-SetupLogs")
        .join(format!("setup-{stamp}.log"))
}

pub fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn normalize_dir(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut cleaned = Vec::new();
    for comp in abs.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !matches!(
                    cleaned.last(),
                    Some(std::path::Component::RootDir | std::path::Component::Prefix(_))
                ) {
                    cleaned.pop();
                }
            }
            c => cleaned.push(c),
        }
    }
    let out: PathBuf = cleaned.into_iter().collect();
    let s = out.to_string_lossy();
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let trimmed = if stripped.len() > 3 {
        stripped.trim_end_matches(['\\', '/'])
    } else {
        stripped
    };
    if trimmed.is_empty() {
        PathBuf::from(raw.as_ref())
    } else {
        PathBuf::from(trimmed)
    }
}

pub fn canonical_or_normalized(path: &Path) -> PathBuf {
    let norm = normalize_dir(path);
    if let Ok(canon) = fs::canonicalize(&norm) {
        return normalize_dir(&canon);
    }
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    let mut cursor = norm.as_path();
    while let Some(parent) = cursor.parent() {
        if let Some(name) = cursor.file_name() {
            suffix.push(name.to_os_string());
        }
        if let Ok(mut resolved) = fs::canonicalize(parent) {
            for part in suffix.iter().rev() {
                resolved.push(part);
            }
            return normalize_dir(&resolved);
        }
        cursor = parent;
    }
    norm
}

fn eq_path(a: &Path, b: &Path) -> bool {
    canonical_or_normalized(a)
        .to_string_lossy()
        .eq_ignore_ascii_case(&canonical_or_normalized(b).to_string_lossy())
}

pub fn is_drive_root(path: &Path) -> bool {
    let norm = normalize_dir(path);
    let s = norm.to_string_lossy();
    let trimmed = s.trim_end_matches(['\\', '/']);
    (trimmed.len() == 2 && trimmed.as_bytes()[1] == b':') || s == "\\" || s == "/"
}

pub fn checked_child_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let norm_root = normalize_dir(root);
    let mut root_prefix = norm_root.to_string_lossy().to_string();
    if !root_prefix.ends_with('\\') {
        root_prefix.push('\\');
    }
    let rel_norm = relative.replace('/', "\\");
    ensure!(
        !rel_norm.is_empty() && !Path::new(&rel_norm).is_absolute(),
        "Invalid package path: {relative}"
    );
    let full = normalize_dir(&norm_root.join(&rel_norm));
    let full_s = full.to_string_lossy();
    ensure!(
        full_s.len() > root_prefix.len()
            && full_s[..root_prefix.len()].eq_ignore_ascii_case(&root_prefix),
        "Invalid package path: {relative}"
    );
    Ok(full)
}

pub fn assert_no_reparse_points(path: &Path) -> Result<()> {
    let norm = normalize_dir(path);
    for ancestor in norm.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) => ensure!(
                meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                "Path uses a junction/symlink: {}",
                ancestor.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn clear_readonly_if_exists(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn set_normal_attributes(path: &Path) {
    let w = to_wide(&path.to_string_lossy());
    unsafe {
        let _ = SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_NORMAL);
    }
}

fn set_visible_archive(path: &Path) {
    let w = to_wide(&path.to_string_lossy());
    unsafe {
        let _ = SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_ARCHIVE);
    }
}

pub fn sha256_file(path: &Path) -> Result<(u64, String)> {
    let mut file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((total, format!("{:X}", hasher.finalize())))
}

fn read_json_strip_bom<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let raw = fs::read_to_string(path).with_context(|| format!("Cannot read {}", path.display()))?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    Ok(serde_json::from_str(trimmed)?)
}

fn write_json_pretty<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_vec_pretty(value)?;
    fs::write(path, data)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Registry helpers
// ---------------------------------------------------------------------------

pub fn read_reg_string(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    unsafe {
        let mut key = HKEY::default();
        let w_sub = to_wide(subkey);
        RegOpenKeyExW(root, PCWSTR(w_sub.as_ptr()), 0, KEY_READ, &mut key)
            .ok()
            .ok()?;
        let mut buf = vec![0u8; 65536];
        let mut size = buf.len() as u32;
        let w_name = to_wide(name);
        let res = RegQueryValueExW(
            key,
            PCWSTR(w_name.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        res.ok().ok()?;
        let units: Vec<u16> = buf[..(size as usize).min(buf.len())]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let s = String::from_utf16(&units).ok()?;
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

pub fn write_hkcu_string(subkey: &str, name: &str, value: &str) -> Result<()> {
    unsafe {
        let mut key = HKEY::default();
        let w_sub = to_wide(subkey);
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(w_sub.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()
        .context("Cannot open/create HKCU registry key")?;
        let w_name = to_wide(name);
        let w_val = to_wide(value);
        let bytes: &[u8] =
            std::slice::from_raw_parts(w_val.as_ptr() as *const u8, w_val.len() * 2);
        let res = RegSetValueExW(key, PCWSTR(w_name.as_ptr()), 0, REG_SZ, Some(bytes));
        let _ = RegCloseKey(key);
        res.ok().context("Cannot write HKCU registry value")?;
        Ok(())
    }
}

pub fn delete_hkcu_value(subkey: &str, name: &str) -> Result<()> {
    unsafe {
        let mut key = HKEY::default();
        let w_sub = to_wide(subkey);
        let open_res = RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(w_sub.as_ptr()), 0, KEY_WRITE, &mut key);
        if open_res.0 == ERROR_FILE_NOT_FOUND.0 {
            return Ok(());
        }
        open_res.ok().context("Cannot open HKCU key for deletion")?;
        let w_name = to_wide(name);
        let del_res = RegDeleteValueW(key, PCWSTR(w_name.as_ptr()));
        let _ = RegCloseKey(key);
        if del_res.0 == ERROR_FILE_NOT_FOUND.0 {
            return Ok(());
        }
        del_res.ok().context("Cannot delete HKCU registry value")?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Process discovery & termination
// ---------------------------------------------------------------------------

pub fn stop_processes_matching_paths(target_paths: &[PathBuf], wait_ms: u32) -> Result<()> {
    if target_paths.is_empty() {
        return Ok(());
    }
    let normalized_targets: Vec<PathBuf> = target_paths.iter().map(|p| normalize_dir(p)).collect();
    let target_names: Vec<String> = normalized_targets
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .collect();

    stop_matching_processes(wait_ms, |exe_name, full_path| {
        let lower_name = exe_name.to_ascii_lowercase();
        if !target_names.contains(&lower_name) {
            return false;
        }
        full_path
            .map(|p| normalized_targets.iter().any(|t| eq_path(t, p)))
            .unwrap_or(false)
    })
}

pub fn stop_processes_by_names(exe_names: &[&str], wait_ms: u32) -> Result<()> {
    if exe_names.is_empty() {
        return Ok(());
    }
    let lower_names: Vec<String> = exe_names.iter().map(|n| n.to_ascii_lowercase()).collect();
    stop_matching_processes(wait_ms, |exe_name, _full_path| {
        lower_names.contains(&exe_name.to_ascii_lowercase())
    })
}

pub fn stop_processes_under_dir(dir: &Path, exe_names: &[&str], wait_ms: u32) -> Result<()> {
    let norm_dir = normalize_dir(dir);
    let mut prefix = norm_dir.to_string_lossy().to_string();
    if !prefix.ends_with('\\') {
        prefix.push('\\');
    }
    let lower_names: Vec<String> = exe_names.iter().map(|n| n.to_ascii_lowercase()).collect();

    stop_matching_processes(wait_ms, |exe_name, full_path| {
        if !lower_names.contains(&exe_name.to_ascii_lowercase()) {
            return false;
        }
        full_path
            .map(|p| {
                let s = normalize_dir(p).to_string_lossy().to_string();
                s.len() > prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(&prefix)
            })
            .unwrap_or(false)
    })
}

fn stop_matching_processes<F>(wait_ms: u32, predicate: F) -> Result<()>
where
    F: Fn(&str, Option<&Path>) -> bool,
{
    let self_pid = std::process::id();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
            .context("CreateToolhelp32Snapshot failed")?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut pids_to_stop = Vec::new();
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID != 0 && entry.th32ProcessID != self_pid {
                    let exe_name = from_wide_slice(&entry.szExeFile);
                    let full_path = query_process_image_path(entry.th32ProcessID);
                    if predicate(&exe_name, full_path.as_deref()) {
                        pids_to_stop.push(entry.th32ProcessID);
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);

        for pid in pids_to_stop {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                let _ = TerminateProcess(handle, 1);
                let wait_res = WaitForSingleObject(handle, wait_ms);
                let _ = CloseHandle(handle);
                ensure!(
                    wait_res == WAIT_OBJECT_0,
                    "Installed application did not stop (PID {pid})."
                );
            }
        }
    }
    Ok(())
}

fn query_process_image_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 4096];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && len > 0 {
            Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Authenticode verification & WebView2 installer
// ---------------------------------------------------------------------------

pub fn verify_microsoft_authenticode(file_path: &Path, allow_network: bool) -> Result<()> {
    let w_path = to_wide(&file_path.to_string_lossy());
    unsafe {
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(w_path.as_ptr()),
            ..Default::default()
        };
        let mut trust_data = WINTRUST_DATA {
            cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: if allow_network {
                WTD_REVOKE_WHOLECHAIN
            } else {
                WTD_REVOKE_NONE
            },
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 {
                pFile: &mut file_info,
            },
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: if allow_network {
                Default::default()
            } else {
                WTD_CACHE_ONLY_URL_RETRIEVAL
            },
            ..Default::default()
        };
        let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let status = WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut trust_data as *mut _ as *mut core::ffi::c_void,
        );
        trust_data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut trust_data as *mut _ as *mut core::ffi::c_void,
        );
        ensure!(
            status == 0,
            "Authenticode signature verification failed (0x{:08x}) for {}",
            status as u32,
            file_path.display()
        );

        let mut store = HCERTSTORE::default();
        CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            w_path.as_ptr() as *const core::ffi::c_void,
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            None,
            None,
            None,
            Some(&mut store),
            None,
            None,
        )
        .context("Cannot inspect embedded code signing certificate")?;

        let mut is_microsoft = false;
        let mut prev = std::ptr::null();
        loop {
            let ctx = CertEnumCertificatesInStore(store, Some(prev));
            if ctx.is_null() {
                break;
            }
            if let Some(info) = (*ctx).pCertInfo.as_ref() {
                let mut name_buf = vec![0u16; 1024];
                let chars = CertNameToStrW(
                    X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                    &info.Subject,
                    CERT_X500_NAME_STR,
                    Some(&mut name_buf),
                );
                if chars > 0 {
                    let subj = from_wide_slice(&name_buf);
                    if subj.contains("O=Microsoft Corporation")
                        || subj.contains("O=\"Microsoft Corporation\"")
                    {
                        is_microsoft = true;
                        break;
                    }
                }
            }
            prev = ctx;
        }
        let _ = CertCloseStore(store, 0);
        ensure!(
            is_microsoft,
            "Installer certificate is not issued to Microsoft Corporation."
        );
    }
    Ok(())
}

pub fn get_webview2_version() -> Option<String> {
    let subkeys = [
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_ID}"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_ID}"),
        ),
        (
            HKEY_CURRENT_USER,
            format!(r"Software\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_ID}"),
        ),
    ];
    for (hive, subkey) in &subkeys {
        if let Some(pv) = read_reg_string(*hive, subkey, "pv") {
            if pv != "0.0.0.0" {
                return Some(pv);
            }
        }
    }
    None
}

fn run_webview2_installer(installer: &Path) -> Result<()> {
    let mut child = Command::new(installer)
        .args(["/silent", "/install"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("Cannot start WebView2 installer {}", installer.display()))?;

    let deadline = Instant::now() + Duration::from_secs(600);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            bail!("WebView2 installation timed out after 10 minutes. Check Internet access or contact IT, then run Setup again.");
        }
        std::thread::sleep(Duration::from_millis(250));
    };

    ensure!(
        get_webview2_version().is_some(),
        "WebView2 Runtime installation failed (exit {:?}). Check Internet access, Windows installation permissions or client policy, then run Setup again.",
        status.code()
    );
    Ok(())
}

pub fn ensure_webview2(source_dir: &Path, mode: &str, log: &SetupLogger) -> Result<()> {
    if let Some(version) = get_webview2_version() {
        log.line(&format!("WebView2 Runtime available: {version}"));
        return Ok(());
    }
    match mode {
        "system" => {
            bail!("Ban Lite khong kem Microsoft Edge WebView2 Runtime. May chua co WebView2: can cai Runtime rieng roi chay lai Setup. Khong co file nao duoc tai tu dong.");
        }
        "bootstrapper" => {
            let temp_dir = source_dir.join(format!("webview2-online-{}", uuid::Uuid::new_v4().simple()));
            fs::create_dir_all(&temp_dir)?;
            let installer = temp_dir.join("MicrosoftEdgeWebview2Setup.exe");
            let res = (|| -> Result<()> {
                log.line("WebView2 is missing. Downloading the Microsoft bootstrapper (Internet required)...");
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(120))
                    .redirects(5)
                    .build();
                let resp = agent
                    .get(WEBVIEW2_BOOTSTRAPPER_URL)
                    .call()
                    .map_err(|e| anyhow::anyhow!("Cannot download Microsoft WebView2. Check the Internet connection or proxy, then run Setup again. {e}"))?;
                let mut reader = resp.into_reader();
                let mut out = File::create(&installer)?;
                std::io::copy(&mut reader, &mut out)?;
                out.sync_all()?;
                drop(out);

                verify_microsoft_authenticode(&installer, true)?;
                log.line("Installing Microsoft WebView2 silently; the bootstrapper downloads the Runtime from Microsoft...");
                run_webview2_installer(&installer)?;
                log.line("Microsoft WebView2 Runtime installed and detected.");
                Ok(())
            })();
            let _ = fs::remove_file(&installer);
            let _ = fs::remove_dir(&temp_dir);
            res
        }
        "bundled" | "" => {
            let wv_dir = normalize_dir(source_dir).join("WebView2");
            let meta_path = wv_dir.join("runtime.json");
            ensure!(
                meta_path.is_file(),
                "Missing WebView2 package metadata. Please extract the complete Setup package."
            );
            let meta: Value = read_json_strip_bom(&meta_path)?;
            let expected_size = meta["size"].as_u64().context("Missing WebView2 runtime size")?;
            let expected_sha = meta["sha256"].as_str().context("Missing WebView2 runtime sha256")?;
            let installer_name = meta["fileName"]
                .as_str()
                .unwrap_or("MicrosoftEdgeWebView2RuntimeInstallerX64.exe");
            let installer = wv_dir.join(installer_name);
            ensure!(
                installer.is_file(),
                "Missing Microsoft WebView2 offline installer. Please extract the complete Setup package."
            );
            let (actual_size, actual_sha) = sha256_file(&installer)?;
            ensure!(
                actual_size == expected_size && actual_sha.eq_ignore_ascii_case(expected_sha),
                "Microsoft WebView2 offline installer checksum is invalid. Please extract the complete Setup package again."
            );
            verify_microsoft_authenticode(&installer, false)?;
            log.line("Installing Microsoft WebView2 Runtime from the bundled offline installer (no internet required)...");
            run_webview2_installer(&installer)?;
            log.line("Microsoft WebView2 Runtime installed.");
            Ok(())
        }
        other => bail!("Unknown WebView2 installation mode: {other}"),
    }
}

// ---------------------------------------------------------------------------
// Chrome / Edge extension discovery & transactional update
// ---------------------------------------------------------------------------

pub fn is_tentamus_extension(manifest: &Value) -> bool {
    if manifest["manifest_version"].as_u64() != Some(3) {
        return false;
    }
    let name = manifest["name"].as_str().unwrap_or("");
    let name_lower = name.to_ascii_lowercase();
    if !name_lower.contains("tentamus") && !name_lower.contains("vietnq") {
        return false;
    }
    let mut scripts = HashSet::new();
    let mut matches = Vec::new();
    if let Some(arr) = manifest["content_scripts"].as_array() {
        for item in arr {
            if let Some(js) = item["js"].as_array() {
                for j in js {
                    if let Some(s) = j.as_str() {
                        scripts.insert(s.to_string());
                    }
                }
            }
            if let Some(m) = item["matches"].as_array() {
                for pat in m {
                    if let Some(s) = pat.as_str() {
                        matches.push(s.to_string());
                    }
                }
            }
        }
    }
    let has_scripts = scripts.contains("arito_hook.js") && scripts.contains("m1a_dkkn.js");
    let has_arito_match = matches.iter().any(|m| {
        let low = m.to_ascii_lowercase();
        low == "https://*.arito.vn/*" || low == "http://*.arito.vn/*"
    });
    has_scripts && has_arito_match
}

pub fn discover_extension_paths(custom_roots: Option<&[PathBuf]>) -> Vec<PathBuf> {
    let default_roots: Vec<PathBuf> = match local_app_data() {
        Some(local) => vec![
            local.join(r"Google\Chrome\User Data"),
            local.join(r"Microsoft\Edge\User Data"),
        ],
        None => Vec::new(),
    };
    let roots = custom_roots.unwrap_or(&default_roots);
    let mut found: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for profile in entries.flatten() {
            let prof_path = profile.path();
            if !prof_path.is_dir() {
                continue;
            }
            for pref_name in ["Preferences", "Secure Preferences"] {
                let pref_file = prof_path.join(pref_name);
                if !pref_file.is_file() {
                    continue;
                }
                let Ok(json) = read_json_strip_bom::<Value>(&pref_file) else {
                    continue;
                };
                let Some(settings) = json["extensions"]["settings"].as_object() else {
                    continue;
                };
                for (_ext_id, entry) in settings {
                    if entry["location"].as_u64() != Some(4) {
                        continue;
                    }
                    let Some(raw_path) = entry["path"].as_str() else {
                        continue;
                    };
                    if raw_path.is_empty() {
                        continue;
                    }
                    let p = PathBuf::from(raw_path);
                    let candidate = if p.is_absolute() {
                        normalize_dir(&p)
                    } else {
                        normalize_dir(&prof_path.join(p))
                    };
                    if is_drive_root(&candidate) {
                        continue;
                    }
                    let manifest_path = candidate.join("manifest.json");
                    let mut owned = false;
                    if manifest_path.is_file() {
                        if let Ok(m) = read_json_strip_bom::<Value>(&manifest_path) {
                            owned = is_tentamus_extension(&m);
                        }
                    } else if candidate
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|leaf| {
                            leaf.eq_ignore_ascii_case("VietNQ_Arito_Extension")
                                || leaf.eq_ignore_ascii_case("Tentamus_Lab_Assistant_Extension")
                        })
                    {
                        owned = is_tentamus_extension(&entry["manifest"]);
                        if !owned {
                            if let Some(parent) = candidate.parent() {
                                let receipt_path = parent.join("installed-files.json");
                                if let Ok(r) = read_json_strip_bom::<InstalledReceipt>(&receipt_path) {
                                    owned = eq_path(Path::new(&r.install_directory), parent)
                                        && r.files.iter().any(|f| {
                                            f == "Tentamus_Lab_Assistant_Extension/manifest.json"
                                                || f == "VietNQ_Arito_Extension/manifest.json"
                                        });
                                }
                            }
                        }
                    }
                    if owned {
                        let key = candidate.to_string_lossy().to_ascii_lowercase();
                        if seen.insert(key) {
                            found.push(candidate);
                        }
                    }
                }
            }
        }
    }
    found.sort();
    found
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    clear_readonly_if_exists(path);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ext");
    let temp = path.with_file_name(format!("{file_name}.tentamus-{}.tmp", uuid::Uuid::new_v4().simple()));
    let write_res = (|| -> Result<()> {
        let mut f = File::create(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&temp);
    }
    write_res
}

#[derive(Clone, Debug)]
struct ExtChange {
    path: PathBuf,
    backup: PathBuf,
    existed: bool,
}

pub struct ExtensionTransaction {
    changes: Vec<ExtChange>,
    pub targets: Vec<PathBuf>,
    version: String,
}

fn collect_files_recursive(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(root)? {
        let p = entry?.path();
        if p.is_dir() {
            out.extend(collect_files_recursive(&p)?);
        } else if p.is_file() {
            out.push(p);
        }
    }
    out.sort();
    Ok(out)
}

pub fn update_tentamus_extension(
    source_dir: &Path,
    candidates: &[PathBuf],
    backup_dir: &Path,
) -> Result<ExtensionTransaction> {
    let source = normalize_dir(source_dir);
    let manifest_src: Value = read_json_strip_bom(&source.join("manifest.json"))?;
    ensure!(
        is_tentamus_extension(&manifest_src),
        "Package is not a Tentamus Arito extension."
    );
    let version = manifest_src["version"].as_str().unwrap_or("0.0.0").to_string();
    fs::create_dir_all(backup_dir)?;

    let mut unique_targets = Vec::new();
    let mut seen_targets = HashSet::new();
    for c in candidates {
        let norm = normalize_dir(c);
        let key = norm.to_string_lossy().to_ascii_lowercase();
        if seen_targets.insert(key) {
            unique_targets.push(norm);
        }
    }

    let mut tx = ExtensionTransaction {
        changes: Vec::new(),
        targets: Vec::new(),
        version,
    };

    let result = (|| -> Result<()> {
        let all_src = collect_files_recursive(&source)?;
        let mut ordered_src: Vec<PathBuf> = all_src
            .iter()
            .filter(|p| {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                name != "manifest.json" && name != "update-state.json"
            })
            .cloned()
            .collect();
        ordered_src.push(source.join("manifest.json"));

        for target in unique_targets {
            ensure!(!is_drive_root(&target), "Extension target cannot be a drive root.");
            assert_no_reparse_points(&target)?;
            fs::create_dir_all(&target)?;
            tx.targets.push(target.clone());

            let existing_manifest_path = target.join("manifest.json");
            let existing_manifest: Option<Value> = if existing_manifest_path.is_file() {
                let parsed: Value = read_json_strip_bom(&existing_manifest_path)?;
                ensure!(
                    is_tentamus_extension(&parsed),
                    "Refusing to replace another extension: {}",
                    target.display()
                );
                Some(parsed)
            } else {
                None
            };

            let state_path = target.join("update-state.json");
            let state_existed = state_path.is_file();
            let state_backup = backup_dir.join(format!("{}.bin", uuid::Uuid::new_v4().simple()));
            if state_existed {
                fs::copy(&state_path, &state_backup)?;
            }
            write_file_atomic(&state_path, br#"{"ready":false}"#)?;
            tx.changes.push(ExtChange {
                path: state_path,
                backup: state_backup,
                existed: state_existed,
            });

            for src_file in &ordered_src {
                let rel = src_file
                    .strip_prefix(&source)
                    .context("Invalid extension relative path")?
                    .to_string_lossy()
                    .replace('\\', "/");
                let dst_path = checked_child_path(&target, &rel)?;
                assert_no_reparse_points(&dst_path)?;

                let mut bytes = fs::read(src_file)?;
                if rel == "manifest.json" && manifest_src["key"].as_str().is_none() {
                    if let Some(existing_key) = existing_manifest
                        .as_ref()
                        .and_then(|m| m["key"].as_str())
                    {
                        let mut copy = manifest_src.clone();
                        if let Some(obj) = copy.as_object_mut() {
                            obj.insert("key".to_string(), Value::String(existing_key.to_string()));
                        }
                        bytes = serde_json::to_vec_pretty(&copy)?;
                    }
                }

                let existed = dst_path.is_file();
                let backup = backup_dir.join(format!("{}.bin", uuid::Uuid::new_v4().simple()));
                if existed {
                    fs::copy(&dst_path, &backup)?;
                }
                write_file_atomic(&dst_path, &bytes)?;
                tx.changes.push(ExtChange {
                    path: dst_path.clone(),
                    backup,
                    existed,
                });
                let verify = fs::read(&dst_path)?;
                ensure!(verify == bytes, "Extension verification failed: {}", dst_path.display());
            }
        }
        Ok(())
    })();

    if result.is_err() {
        undo_tentamus_extension_update(&tx);
    }
    result?;
    Ok(tx)
}

pub fn undo_tentamus_extension_update(tx: &ExtensionTransaction) {
    for change in tx.changes.iter().rev() {
        if change.existed {
            if let Ok(bytes) = fs::read(&change.backup) {
                let _ = write_file_atomic(&change.path, &bytes);
            }
        } else if change.path.is_file() {
            clear_readonly_if_exists(&change.path);
            let _ = fs::remove_file(&change.path);
        }
    }
}

pub fn complete_tentamus_extension_update(tx: &ExtensionTransaction, rollback: bool) {
    let payload = serde_json::to_vec(&json!({
        "ready": true,
        "version": tx.version,
        "rollback": rollback,
    }))
    .unwrap_or_else(|_| br#"{"ready":true}"#.to_vec());
    for target in &tx.targets {
        let _ = write_file_atomic(&target.join("update-state.json"), &payload);
    }
}

// ---------------------------------------------------------------------------
// Desktop integration & legacy shortcut archival
// ---------------------------------------------------------------------------

pub fn get_desktop_directory() -> Result<PathBuf> {
    unsafe {
        let pwstr = SHGetKnownFolderPath(&FOLDERID_Desktop, KNOWN_FOLDER_FLAG(0), None)
            .context("Windows did not return the current user Desktop folder.")?;
        let text = pwstr.to_string().unwrap_or_default();
        CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
        ensure!(!text.is_empty(), "Windows did not return the current user Desktop folder.");
        Ok(normalize_dir(Path::new(&text)))
    }
}

fn resolve_lnk_target_basic(lnk_path: &Path) -> Option<PathBuf> {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let res = (|| -> Option<PathBuf> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            let w_lnk = to_wide(&lnk_path.to_string_lossy());
            file.Load(PCWSTR(w_lnk.as_ptr()), STGM_READ).ok()?;
            let mut buf = vec![0u16; 2048];
            let mut fd = WIN32_FIND_DATAW::default();
            let _ = link.GetPath(&mut buf, &mut fd, 0);
            let target = from_wide_slice(&buf);
            if target.is_empty() {
                None
            } else {
                Some(normalize_dir(Path::new(&target)))
            }
        })();
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

#[derive(Clone, Debug)]
pub struct DesktopInstallResult {
    pub path: PathBuf,
    pub sha256: String,
    pub legacy_shortcut_backup: Option<PathBuf>,
}

fn write_install_location(install: &Path, location_override: Option<&Path>) -> Result<PathBuf> {
    let location_path = match location_override {
        Some(p) => p.to_path_buf(),
        None => local_app_data()
            .context("LOCALAPPDATA not set")?
            .join("VietNQFileTool-SetupLogs/install-location.json"),
    };
    write_json_pretty(
        &location_path,
        &json!({ "installDirectory": install.to_string_lossy() }),
    )?;
    Ok(location_path)
}

pub fn install_desktop_launcher(
    install_dir: &Path,
    desktop_override: Option<&Path>,
    location_override: Option<&Path>,
) -> Result<DesktopInstallResult> {
    let install = canonical_or_normalized(install_dir);
    let desktop = match desktop_override {
        Some(p) => canonical_or_normalized(p),
        None => get_desktop_directory()?,
    };
    fs::create_dir_all(&desktop)?;

    let launcher = install.join("Tentamus Lab Assistant Launcher.exe");
    let desktop_exe = desktop.join("Tentamus Lab Assistant.exe");
    let mut last_copy_err = None;
    for attempt in 0..3 {
        if desktop_exe.exists() {
            set_normal_attributes(&desktop_exe);
        }
        match fs::copy(&launcher, &desktop_exe) {
            Ok(_) => {
                last_copy_err = None;
                break;
            }
            Err(err) => {
                last_copy_err = Some(err);
                if attempt < 2 {
                    std::thread::sleep(Duration::from_millis(400));
                }
            }
        }
    }
    if let Some(err) = last_copy_err {
        return Err(err).with_context(|| {
            format!(
                "Cannot copy desktop launcher {} -> {}",
                launcher.display(),
                desktop_exe.display()
            )
        });
    }
    // Ensure hidden/read-only launcher replaced in-place becomes visible again.
    set_visible_archive(&desktop_exe);

    let (_, desktop_hash) = sha256_file(&desktop_exe)?;
    let (_, launcher_hash) = sha256_file(&launcher)?;
    ensure!(
        desktop_hash.eq_ignore_ascii_case(&launcher_hash),
        "Desktop EXE verification failed."
    );

    let location_path = write_install_location(&install, location_override)?;

    let mut legacy_backup = None;
    let legacy_link = desktop.join("VietNQ File Tool (Cau hinh).lnk");
    if legacy_link.is_file() {
        if let Some(target) = resolve_lnk_target_basic(&legacy_link) {
            let mut known_folders = vec![install.clone(), PathBuf::from(r"C:\VietNQFileTool")];
            if let Some(local) = local_app_data() {
                known_folders.push(local.join("VietNQFileTool"));
            }
            if known_folders
                .iter()
                .any(|folder| eq_path(&folder.join("VietNQFileBridge.exe"), &target))
            {
                if let Some(loc_parent) = location_path.parent() {
                    let backup_dir = loc_parent.join("legacy-shortcuts");
                    fs::create_dir_all(&backup_dir)?;
                    let backup_path =
                        backup_dir.join(format!("VietNQ File Tool-{}.lnk", uuid::Uuid::new_v4()));
                    if fs::rename(&legacy_link, &backup_path).is_ok() {
                        legacy_backup = Some(backup_path);
                    }
                }
            }
        }
    }

    Ok(DesktopInstallResult {
        path: desktop_exe,
        sha256: desktop_hash,
        legacy_shortcut_backup: legacy_backup,
    })
}

// ---------------------------------------------------------------------------
// Native PDF/OCR resources
// ---------------------------------------------------------------------------

pub fn install_native_resources(source_dir: &Path, install_dir: &Path) -> Result<()> {
    let source = normalize_dir(source_dir).join("PDFRenamer");
    let install_root = normalize_dir(install_dir);
    let destination = checked_child_path(&install_root, "PDFRenamer")?;

    ensure!(
        source.join("pdfium.dll").is_file(),
        "Missing native PDFium package."
    );
    ensure!(
        source.join("tesseract-ocr/tesseract.exe").is_file(),
        "Missing native OCR package."
    );

    stop_processes_under_dir(&destination, &["PDFRenameEngine.exe", "LocalPDFRenamer.exe"], 15_000)?;
    fs::create_dir_all(&destination)?;

    for src_file in collect_files_recursive(&source)? {
        let rel = src_file
            .strip_prefix(&source)
            .context("Invalid PDFRenamer relative path")?
            .to_string_lossy()
            .replace('\\', "/");
        let dst = checked_child_path(&destination, &rel)?;
        if rel != "rules.json" || !dst.exists() {
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            clear_readonly_if_exists(&dst);
            fs::copy(&src_file, &dst).with_context(|| {
                format!("Cannot copy {} to {}", src_file.display(), dst.display())
            })?;
        }
    }

    for legacy_name in LEGACY_NATIVE_ARTIFACTS {
        let legacy = checked_child_path(&destination, legacy_name)?;
        if legacy.is_dir() {
            let _ = fs::remove_dir_all(&legacy);
        } else if legacy.is_file() {
            clear_readonly_if_exists(&legacy);
            let _ = fs::remove_file(&legacy);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Copy & Verification + Main Install
// ---------------------------------------------------------------------------

fn copy_checked(source_dir: &Path, dest_dir: &Path, relative: &str, expected_sha256: &str) -> Result<()> {
    let from = checked_child_path(source_dir, relative)?;
    let to = checked_child_path(dest_dir, relative)?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    clear_readonly_if_exists(&to);
    fs::copy(&from, &to)
        .with_context(|| format!("Cannot copy [{}] to [{}]", from.display(), to.display()))?;
    ensure!(
        to.is_file(),
        "File disappeared after copying: {}. Check the client's security software or Windows policy.",
        to.display()
    );
    let (_, actual_hash) = sha256_file(&to)?;
    ensure!(
        actual_hash.eq_ignore_ascii_case(expected_sha256),
        "Installed file verification failed: {}",
        to.display()
    );
    Ok(())
}

fn check_live_bridge() -> Option<PathBuf> {
    let resp = ureq::get(PING_URL).timeout(Duration::from_secs(2)).call().ok()?;
    let val: Value = resp.into_json().ok()?;
    if val["ok"].as_bool() != Some(true) || val["engine"].as_str() != Some("rust") {
        return None;
    }
    let folder_str = val["installDirectory"]
        .as_str()
        .map(str::to_string)
        .or_else(|| {
            val["extDir"]
                .as_str()
                .and_then(|s| Path::new(s).parent())
                .map(|p| p.to_string_lossy().to_string())
        })?;
    let folder = normalize_dir(Path::new(&folder_str));
    let candidates = [
        folder.join("Tentamus Lab Assistant.exe"),
        folder.join("VietNQFileBridge.exe"),
    ];
    // Confirm a process actually owns that path.
    let owns_live = unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return None;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut matched = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let name = from_wide_slice(&entry.szExeFile);
                if name.eq_ignore_ascii_case("Tentamus Lab Assistant.exe")
                    || name.eq_ignore_ascii_case("VietNQFileBridge.exe")
                {
                    if let Some(p) = query_process_image_path(entry.th32ProcessID) {
                        if candidates.iter().any(|c| eq_path(c, &p)) {
                            matched = true;
                            break;
                        }
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        matched
    };
    if owns_live {
        Some(folder)
    } else {
        None
    }
}

pub fn run_install(opts: &InstallOptions) -> Result<()> {
    let log = SetupLogger::new(&opts.log_path)?;
    let source = canonical_or_normalized(&opts.source_dir);
    let mut destination = canonical_or_normalized(&opts.install_dir);
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "unknown".to_string());
    log.line(&format!(
        "User={user}; source={}; destination={}",
        source.display(),
        destination.display()
    ));
    log.line("Engine=pure-rust-setup; 64-bit=True");

    let mut target_exe = destination.join("Tentamus Lab Assistant.exe");
    let mut phase = "Preparing installation";
    let mut rollback_exe: Option<PathBuf> = None;
    let mut started_child: Option<std::process::Child> = None;
    let mut archived_files: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut extension_tx: Option<ExtensionTransaction> = None;
    let mut previous_snapshot: Option<String> = None;
    let mut backup_root = destination.clone();
    let mut warnings: Vec<String> = Vec::new();

    let run_result = (|| -> Result<()> {
        ensure!(
            !eq_path(&source, &destination),
            "Run Setup from its package, not from the installed application folder."
        );
        ensure!(
            !is_drive_root(&destination),
            "Choose a dedicated application folder, not a drive root."
        );

        phase = "Validating the complete package";
        let manifest_path = source.join("package-manifest.json");
        let manifest: PackageManifest = read_json_strip_bom(&manifest_path)?;
        for entry in &manifest.files {
            let p = checked_child_path(&source, &entry.path)?;
            ensure!(p.is_file(), "Missing package file: {}", p.display());
            let (actual_bytes, actual_sha) = sha256_file(&p)?;
            ensure!(
                actual_bytes == entry.bytes && actual_sha.eq_ignore_ascii_case(&entry.sha256),
                "Damaged package file: {}",
                p.display()
            );
        }
        let main_entry = manifest
            .files
            .iter()
            .find(|f| f.path == "Tentamus Lab Assistant.exe")
            .context("Package does not contain the Rust application.")?;
        let main_expected_sha = main_entry.sha256.clone();
        let application_files: Vec<&ManifestFile> = manifest
            .files
            .iter()
            .filter(|f| f.install && !f.path.starts_with("WebView2/"))
            .collect();

        phase = "Checking installation folder write access";
        fs::create_dir_all(&destination)?;
        destination = canonical_or_normalized(&destination);
        target_exe = destination.join("Tentamus Lab Assistant.exe");
        backup_root = destination.clone();
        let probe = checked_child_path(
            &destination,
            &format!(".setup-write-{}.tmp", uuid::Uuid::new_v4()),
        )?;
        let probe_res = fs::write(&probe, "write test");
        let _ = fs::remove_file(&probe);
        probe_res?;

        let receipt_path = destination.join("installed-files.json");
        let old_receipt: Option<InstalledReceipt> = if receipt_path.is_file() {
            read_json_strip_bom::<InstalledReceipt>(&receipt_path)
                .ok()
                .filter(|r| eq_path(Path::new(&r.install_directory), &destination))
        } else {
            None
        };

        let mut prev_dir_opt = opts.previous_dir.as_deref().map(normalize_dir);
        if prev_dir_opt.is_none() && !opts.no_integration {
            let mut registered = read_reg_string(HKEY_CURRENT_USER, INSTALL_REG_KEY, "InstallDir");
            if let Some(local) = local_app_data() {
                let loc_file = local.join("VietNQFileTool-SetupLogs/install-location.json");
                if let Ok(v) = read_json_strip_bom::<Value>(&loc_file) {
                    if let Some(dir) = v["installDirectory"].as_str() {
                        registered = Some(dir.to_string());
                    }
                }
            }
            let default_prev = if let Some(reg) = registered {
                PathBuf::from(reg)
            } else if Path::new(r"C:\VietNQFileTool\VietNQFileBridge.exe").is_file() {
                PathBuf::from(r"C:\VietNQFileTool")
            } else {
                local_app_data()
                    .unwrap_or_else(std::env::temp_dir)
                    .join("VietNQFileTool")
            };
            let mut chosen_prev = default_prev;
            if let Some(live_dir) = check_live_bridge() {
                log.line(&format!("Detected running application in: {}", live_dir.display()));
                chosen_prev = live_dir;
            } else {
                log.line("No running Bridge was detected before installation.");
            }
            prev_dir_opt = Some(chosen_prev);
        }

        let previous = prev_dir_opt.unwrap_or_else(|| destination.clone());
        let previous_executables = [
            previous.join("Tentamus Lab Assistant.exe"),
            previous.join("VietNQFileBridge.exe"),
        ];
        let known_previous = previous_executables.iter().any(|p| p.is_file());

        let mut registered_extension_paths = Vec::new();
        if !opts.no_integration {
            registered_extension_paths.extend(discover_extension_paths(None));
            let mut prior_targets: Vec<String> = old_receipt
                .as_ref()
                .map(|r| r.extension_targets.clone())
                .unwrap_or_default();
            let prev_receipt_path = previous.join("installed-files.json");
            if known_previous && prev_receipt_path.is_file() {
                if let Ok(pr) = read_json_strip_bom::<InstalledReceipt>(&prev_receipt_path) {
                    if eq_path(Path::new(&pr.install_directory), &previous) {
                        prior_targets.extend(pr.extension_targets);
                    }
                }
            }
            let mut candidates = vec![
                previous.join("Tentamus_Lab_Assistant_Extension"),
                previous.join("VietNQ_Arito_Extension"),
            ];
            candidates.extend(prior_targets.into_iter().filter(|s| !s.is_empty()).map(PathBuf::from));
            for cand in candidates {
                let m_path = cand.join("manifest.json");
                if m_path.is_file() {
                    if let Ok(m) = read_json_strip_bom::<Value>(&m_path) {
                        if is_tentamus_extension(&m) {
                            registered_extension_paths.push(normalize_dir(&cand));
                        }
                    }
                }
            }
        }

        if !opts.skip_webview2 {
            phase = "Checking or installing Microsoft WebView2";
            let mode = if manifest.webview2_mode.is_empty() {
                "bundled"
            } else {
                manifest.webview2_mode.as_str()
            };
            ensure_webview2(&source, mode, &log)?;
        }

        backup_root = if old_receipt.is_some() && target_exe.is_file() {
            destination.clone()
        } else {
            previous.clone()
        };
        if backup_root.join("installed-files.json").is_file()
            && backup_root.join("Tentamus Lab Assistant.exe").is_file()
        {
            phase = "Saving the previous installed version";
            let snap = version_store::save(&backup_root, &destination)
                .context("Could not save the previous installed version. Its files have been left in place.")?;
            previous_snapshot = Some(snap.id);
            log.line(&format!(
                "Previous version saved in [{}].",
                destination.join("VersionHistory").display()
            ));
        }

        phase = "Stopping the installed application and waiting for file release";
        let mut stop_targets = vec![target_exe.clone()];
        if known_previous {
            stop_targets.extend(previous_executables.clone());
        }
        stop_processes_matching_paths(&stop_targets, 15_000)?;
        if !opts.no_launch {
            // Ensure no stray instance in another folder holds port 47892 or the single-instance mutex.
            stop_processes_by_names(
                &["Tentamus Lab Assistant.exe", "VietNQFileBridge.exe"],
                15_000,
            )?;
            let release_deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < release_deadline {
                if ureq::get(PING_URL)
                    .timeout(Duration::from_millis(200))
                    .call()
                    .is_err()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }

        if target_exe.is_file() {
            let rb = checked_child_path(
                &destination,
                &format!("Tentamus Lab Assistant.previous-{}.exe", uuid::Uuid::new_v4()),
            )?;
            fs::copy(&target_exe, &rb)?;
            rollback_exe = Some(rb);
        }

        phase = "Preserving configuration when changing the installation folder";
        if known_previous
            && !eq_path(&previous, &destination)
            && !destination.join("config.ini").is_file()
        {
            for rel in ["config.ini", "PDFRenamer/rules.json", "rename_undo.json"] {
                let from = checked_child_path(&previous, rel)?;
                let to = checked_child_path(&destination, rel)?;
                if from.is_file() && !to.exists() {
                    if let Some(parent) = to.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(&from, &to)?;
                    log.line(&format!("Preserved {rel} from the previous installation."));
                }
            }
        }

        let fresh = !destination.join("config.ini").is_file();

        phase = "Installing native PDF and OCR resources";
        install_native_resources(&source, &destination)?;
        log.line("Native Rust PDF/OCR installed; legacy interpreter runtime removed.");

        phase = "Copying and verifying application and Chrome/Edge extension";
        for entry in &application_files {
            if entry.path.starts_with("PDFRenamer/")
                || entry.path.starts_with("Tentamus_Lab_Assistant_Extension/")
            {
                continue;
            }
            copy_checked(&source, &destination, &entry.path, &entry.sha256)?;
        }

        phase = "Updating extension in the folders registered with Chrome/Edge";
        let mut ext_targets = vec![destination.join("Tentamus_Lab_Assistant_Extension")];
        ext_targets.extend(registered_extension_paths.clone());
        let ext_backup = source.join(format!("extension-rollback-{}", uuid::Uuid::new_v4().simple()));
        let tx = update_tentamus_extension(
            &source.join("Tentamus_Lab_Assistant_Extension"),
            &ext_targets,
            &ext_backup,
        )?;
        for path in &tx.targets {
            log.line(&format!("Extension updated in place: {}", path.display()));
        }
        extension_tx = Some(tx);

        for entry in application_files
            .iter()
            .filter(|f| f.path.starts_with("PDFRenamer/") && f.path != "PDFRenamer/rules.json")
        {
            let p = checked_child_path(&destination, &entry.path)?;
            let (_, actual_hash) = sha256_file(&p)?;
            ensure!(
                actual_hash.eq_ignore_ascii_case(&entry.sha256),
                "Installed native resource verification failed: {}",
                p.display()
            );
        }

        if fresh {
            let sample = source.join("config.ini.sample");
            if sample.is_file() {
                fs::copy(&sample, destination.join("config.ini"))?;
            }
        }

        let installed_files: Vec<String> = application_files.iter().map(|f| f.path.clone()).collect();
        let mut receipt = InstalledReceipt {
            version: manifest.version.clone(),
            edition: manifest.edition.clone(),
            install_directory: destination.to_string_lossy().to_string(),
            files: installed_files.clone(),
            extension_targets: extension_tx
                .as_ref()
                .map(|t| t.targets.iter().map(|p| p.to_string_lossy().to_string()).collect())
                .unwrap_or_default(),
            desktop_launcher: None,
            desktop_launcher_sha256: None,
        };

        if !opts.no_launch {
            phase = "Starting the installed Rust application";
            match Command::new(&target_exe)
                .arg("--background")
                .current_dir(&destination)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
            {
                Ok(child) => {
                    started_child = Some(child);
                    let deadline = Instant::now() + Duration::from_secs(15);
                    let mut ready = false;
                    let mut last_reported = String::new();
                    let mut last_version = String::new();
                    let mut early_exit: Option<Option<i32>> = None;

                    while Instant::now() < deadline {
                        if let Some(ch) = started_child.as_mut() {
                            if let Ok(Some(st)) = ch.try_wait() {
                                early_exit = Some(st.code());
                            }
                        }
                        if let Ok(resp) = ureq::get(PING_URL).timeout(Duration::from_secs(1)).call() {
                            if let Ok(val) = resp.into_json::<Value>() {
                                if let Some(dir) = val["installDirectory"].as_str() {
                                    last_reported = dir.to_string();
                                }
                                if let Some(ver) = val["version"].as_str() {
                                    last_version = ver.to_string();
                                }
                                if val["ok"].as_bool() == Some(true)
                                    && last_version == manifest.version
                                    && !last_reported.is_empty()
                                    && eq_path(Path::new(&last_reported), &destination)
                                {
                                    ready = true;
                                    break;
                                }
                            }
                        }
                        if early_exit.is_some() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }

                    if !ready {
                        ensure!(
                            target_exe.is_file(),
                            "Application executable disappeared after copying: {}. Check antivirus or Windows policy.",
                            target_exe.display()
                        );
                        let (_, actual_sha) = sha256_file(&target_exe)?;
                        ensure!(
                            actual_sha.eq_ignore_ascii_case(&main_expected_sha),
                            "Installed executable verification failed before launch: {}",
                            target_exe.display()
                        );
                        warnings.push(format!(
                            "Background self-test did not confirm port 47892 within timeout (exit={early_exit:?}, portDir=[{last_reported}], portVer=[{last_version}]). All files passed SHA-256 verification; launch from Finish screen or Desktop."
                        ));
                    }
                }
                Err(err) => {
                    ensure!(
                        target_exe.is_file(),
                        "Application executable disappeared after copying: {}. Check antivirus or Windows policy.",
                        target_exe.display()
                    );
                    let (_, actual_sha) = sha256_file(&target_exe)?;
                    ensure!(
                        actual_sha.eq_ignore_ascii_case(&main_expected_sha),
                        "Installed executable verification failed before launch: {}",
                        target_exe.display()
                    );
                    warnings.push(format!(
                        "Could not pre-start background application (policy/antivirus): {err}. All files passed SHA-256 verification; launch from Finish screen or Desktop."
                    ));
                }
            }
        }

        if !opts.no_integration {
            if let Err(err) = write_hkcu_string(
                INSTALL_REG_KEY,
                "InstallDir",
                &destination.to_string_lossy(),
            ) {
                warnings.push(format!("Could not save installation folder preference: {err}"));
            }

            phase = "Creating user shortcuts and preserving startup preference";
            match install_desktop_launcher(&destination, None, None) {
                Ok(desktop) => {
                    log.line(&format!(
                        "Desktop EXE created and verified: {}",
                        desktop.path.display()
                    ));
                    receipt.desktop_launcher = Some(desktop.path.to_string_lossy().to_string());
                    receipt.desktop_launcher_sha256 = Some(desktop.sha256);
                }
                Err(err) => {
                    let _ = write_install_location(&destination, None);
                    warnings.push(format!(
                        "Desktop EXE could not be created (Desktop folder policy/OneDrive lock): {err}"
                    ));
                }
            }

            let existing_legacy = read_reg_string(HKEY_CURRENT_USER, RUN_REG_KEY, "VietNQFileBridge");
            let existing_branded =
                read_reg_string(HKEY_CURRENT_USER, RUN_REG_KEY, "Tentamus Lab Assistant");
            if fresh || existing_legacy.is_some() || existing_branded.is_some() {
                let run_cmd = format!("\"{}\" --background", target_exe.display());
                match write_hkcu_string(RUN_REG_KEY, "Tentamus Lab Assistant", &run_cmd) {
                    Ok(()) => {
                        let _ = delete_hkcu_value(RUN_REG_KEY, "VietNQFileBridge");
                    }
                    Err(err) => {
                        warnings.push(format!(
                            "Windows startup was not changed (policy/permission): {err}"
                        ));
                    }
                }
            }
        }

        phase = "Archiving obsolete installer, OCR and extension files";
        let mut obsolete: Vec<String> = OBSOLETE_INSTALLER_FILES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        if let Some(old) = &old_receipt {
            for rel in &old.files {
                // Retire only DLLs owned by the old receipt. The loop below
                // excludes files still in the new payload and records rollback paths.
                if rel.starts_with("VietNQ_Arito_Extension/")
                    || (rel.starts_with("PDFRenamer/tesseract-ocr/")
                        && rel.to_ascii_lowercase().ends_with(".dll"))
                {
                    obsolete.push(rel.clone());
                }
            }
        }
        let log_parent = log.path().parent().unwrap_or(Path::new("."));
        let archive_batch = uuid::Uuid::new_v4().to_string();
        for relative in obsolete {
            let Some(old) = &old_receipt else { continue };
            if !old.files.contains(&relative) || installed_files.contains(&relative) {
                continue;
            }
            let old_file = checked_child_path(&destination, &relative)?;
            let inside_registered_ext = registered_extension_paths.iter().any(|ext_path| {
                let mut prefix = normalize_dir(ext_path).to_string_lossy().to_string();
                if !prefix.ends_with('\\') {
                    prefix.push('\\');
                }
                let s = old_file.to_string_lossy();
                s.len() > prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(&prefix)
            });
            if inside_registered_ext {
                continue;
            }
            if old_file.is_file() {
                let backup = log_parent
                    .join("legacy-install-files")
                    .join(&archive_batch)
                    .join(relative.replace('/', "\\"));
                if let Some(bp) = backup.parent() {
                    fs::create_dir_all(bp)?;
                }
                clear_readonly_if_exists(&old_file);
                fs::rename(&old_file, &backup)?;
                archived_files.push((old_file, backup));
                log.line(&format!("Archived obsolete program file: {relative}"));
            }
        }

        let old_ext_dir = checked_child_path(&destination, "VietNQ_Arito_Extension")?;
        if old_receipt.is_some() && old_ext_dir.is_dir() {
            // Empty-directory removal only; keep any unreceipted user files.
            let _ = fs::remove_dir(&old_ext_dir);
        }

        write_json_pretty(&receipt_path, &receipt)?;
        if let Some(tx) = &extension_tx {
            complete_tentamus_extension_update(tx, false);
        }
        for warning in &warnings {
            log.line(&format!("WARNING: {warning}"));
        }
        if let Some(rb) = &rollback_exe {
            let _ = fs::remove_file(rb);
        }
        log.line(&format!(
            "SUCCESS: version {} installed and verified. Extension: {}",
            manifest.version,
            destination.join("Tentamus_Lab_Assistant_Extension").display()
        ));
        log.line(&format!("Setup log: {}", log.path().display()));
        Ok(())
    })();

    if let Err(err) = run_result {
        let message = format!("FAILED during [{phase}]: {err:#}");
        log.line(&message);
        log.line("Setup did not complete. No success message will be shown. Configuration and rules were preserved.");

        if let Some(tx) = &extension_tx {
            undo_tentamus_extension_update(tx);
        }
        for (original, backup) in archived_files.iter().rev() {
            if backup.is_file() && !original.exists() {
                if let Some(parent) = original.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::rename(backup, original);
            }
        }
        if let Some(rb) = &rollback_exe {
            if rb.is_file() {
                if let Some(mut child) = started_child.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                let _ = stop_processes_matching_paths(&[target_exe.clone()], 15_000);
                clear_readonly_if_exists(&target_exe);
                if fs::copy(rb, &target_exe).is_ok() {
                    let _ = fs::remove_file(rb);
                    log.line("Restored the previous application EXE.");
                }
            }
        }
        if let (Some(snap_id), true) = (&previous_snapshot, rollback_exe.is_some() && eq_path(&backup_root, &destination)) {
            let restore_tmp = std::env::temp_dir().join(format!("TentamusSetupRestore-{}", uuid::Uuid::new_v4()));
            let restore_res = (|| -> Result<()> {
                fs::create_dir_all(&restore_tmp)?;
                let pkg = restore_tmp.join("package");
                version_store::stage(&destination, snap_id, &pkg)?;
                run_restore(&destination, &pkg)?;
                Ok(())
            })();
            let _ = fs::remove_dir_all(&restore_tmp);
            if restore_res.is_ok() {
                log.line("Restored saved application files and extension.");
            } else {
                log.line("Could not restore every application file. The saved version is available in VersionHistory.");
            }
        }
        return Err(err);
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Pure-Rust Uninstall
// ---------------------------------------------------------------------------

pub fn run_uninstall(install_dir: &Path) -> Result<()> {
    let root = normalize_dir(install_dir);
    let receipt_path = root.join("installed-files.json");
    let receipt: InstalledReceipt = read_json_strip_bom(&receipt_path)?;
    ensure!(
        eq_path(Path::new(&receipt.install_directory), &root) && !is_drive_root(&root),
        "Invalid application installation record."
    );

    println!("Go cai dat ung dung tai: {}", root.display());
    println!("Giu config.ini, rules.json, cache va du lieu nguoi dung.");

    let exe = root.join("Tentamus Lab Assistant.exe");
    let legacy_exe = root.join("VietNQFileBridge.exe");
    let executables = [exe.clone(), legacy_exe.clone()];
    stop_processes_matching_paths(&executables, 15_000)?;

    for run_name in ["Tentamus Lab Assistant", "VietNQFileBridge"] {
        if let Some(run_val) = read_reg_string(HKEY_CURRENT_USER, RUN_REG_KEY, run_name) {
            let matches_exe = executables.iter().any(|installed| {
                let s = installed.to_string_lossy();
                let quoted = format!("\"{s}\"");
                run_val
                    .get(..quoted.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&quoted))
                    || run_val.eq_ignore_ascii_case(&s)
            });
            if matches_exe {
                delete_hkcu_value(RUN_REG_KEY, run_name)?;
            }
        }
    }

    let mut registered = read_reg_string(HKEY_CURRENT_USER, INSTALL_REG_KEY, "InstallDir");
    if let Some(local) = local_app_data() {
        let loc_file = local.join("VietNQFileTool-SetupLogs/install-location.json");
        if let Ok(v) = read_json_strip_bom::<Value>(&loc_file) {
            if let Some(dir) = v["installDirectory"].as_str() {
                registered = Some(dir.to_string());
            }
        }
    }
    if registered
        .as_deref()
        .is_some_and(|reg| eq_path(Path::new(reg), &root))
    {
        let _ = delete_hkcu_value(INSTALL_REG_KEY, "InstallDir");
    }

    if let Ok(desktop) = get_desktop_directory() {
        let link = desktop.join("VietNQ File Tool (Cau hinh).lnk");
        if link.is_file() {
            if let Some(target) = resolve_lnk_target_basic(&link) {
                if eq_path(&target, &exe) {
                    clear_readonly_if_exists(&link);
                    let _ = fs::remove_file(&link);
                }
            }
        }
    }

    if let (Some(reg), Some(launcher_str), Some(expected_sha)) = (
        registered.as_deref(),
        receipt.desktop_launcher.as_deref(),
        receipt.desktop_launcher_sha256.as_deref(),
    ) {
        if eq_path(Path::new(reg), &root) {
            let launcher = Path::new(launcher_str);
            if launcher.is_file() {
                if let Ok((_, actual_sha)) = sha256_file(launcher) {
                    if actual_sha.eq_ignore_ascii_case(expected_sha) {
                        clear_readonly_if_exists(launcher);
                        let _ = fs::remove_file(launcher);
                    }
                }
            }
        }
    }

    for relative in &receipt.files {
        if matches!(
            relative.as_str(),
            "config.ini" | "PDFRenamer/rules.json" | "uninstall.ps1" | "Go_Cai_Dat.bat"
        ) {
            continue;
        }
        let p = checked_child_path(&root, relative)?;
        if p.is_file() {
            clear_readonly_if_exists(&p);
            let _ = fs::remove_file(&p);
        }
    }

    if receipt_path.is_file() {
        clear_readonly_if_exists(&receipt_path);
        fs::remove_file(&receipt_path)?;
    }

    println!("Da go cac file chuong trinh; giu cau hinh va du lieu.");
    Ok(())
}

// ---------------------------------------------------------------------------
// Pure-Rust Version Restore / Rollback
// ---------------------------------------------------------------------------

struct RestoreJournalEntry {
    path: PathBuf,
    backup: Option<PathBuf>,
}

fn is_restore_owned_path(rel: &str) -> bool {
    rel.starts_with("NOTICES/")
        || rel.starts_with("PDFRenamer/licenses/")
        || rel.starts_with("PDFRenamer/tesseract-ocr/")
        || rel.starts_with("Tentamus_Lab_Assistant_Extension/")
}

pub fn run_restore(root: &Path, payload: &Path) -> Result<()> {
    let root_path = normalize_dir(root);
    let payload_path = normalize_dir(payload);
    let manifest: PackageManifest = read_json_strip_bom(&payload_path.join("package-manifest.json"))?;
    let receipt_path = root_path.join("installed-files.json");
    let mut receipt: InstalledReceipt = read_json_strip_bom(&receipt_path)?;
    ensure!(
        eq_path(&root_path, Path::new(&receipt.install_directory)),
        "Wrong installation directory."
    );
    let is_rollback=version_store::version(&manifest.version)<version_store::version(&receipt.version);

    let temp_dir = std::env::temp_dir().join(format!("TentamusRestoreJournal-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir)?;
    let mut journal: Vec<RestoreJournalEntry> = Vec::new();
    let mut extension_tx: Option<ExtensionTransaction> = None;

    let remember = |target: &Path, journal: &mut Vec<RestoreJournalEntry>| -> Result<()> {
        assert_no_reparse_points(target)?;
        let backup = if target.is_file() {
            let b = temp_dir.join(format!("{}.bak", uuid::Uuid::new_v4().simple()));
            fs::copy(target, &b)?;
            Some(b)
        } else {
            None
        };
        journal.push(RestoreJournalEntry {
            path: target.to_path_buf(),
            backup,
        });
        Ok(())
    };

    let res = (|| -> Result<()> {
        for entry in &manifest.files {
            if entry.path.starts_with("Tentamus_Lab_Assistant_Extension/") {
                continue;
            }
            let to = checked_child_path(&root_path, &entry.path)?;
            assert_no_reparse_points(&to)?;
            let from = checked_child_path(&payload_path, &entry.path)?;
            // Patch payloads also list unchanged runtime/model files. Reuse them
            // without rewriting or changing their timestamps.
            if to.is_file() && sha256_file(&to)? == (entry.bytes, entry.sha256.to_ascii_lowercase()) {
                continue;
            }
            remember(&to, &mut journal)?;
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            clear_readonly_if_exists(&to);
            fs::copy(&from, &to)?;
            let (_, actual_sha) = sha256_file(&to)?;
            ensure!(
                actual_sha.eq_ignore_ascii_case(&entry.sha256),
                "File verification failed: {}",
                to.display()
            );
        }

        let mut ext_targets = vec![root_path.join("Tentamus_Lab_Assistant_Extension")];
        for t in &receipt.extension_targets {
            if !t.is_empty() {
                ext_targets.push(PathBuf::from(t));
            }
        }
        let tx = update_tentamus_extension(
            &payload_path.join("Tentamus_Lab_Assistant_Extension"),
            &ext_targets,
            &temp_dir.join("extension-journal"),
        )?;
        extension_tx = Some(tx);

        let mut files: Vec<String> = manifest.files.iter().map(|f| f.path.clone()).collect();
        for old in receipt.files.clone() {
            if files.contains(&old) {
                continue;
            }
            if old == "PDFRenamer/rules.json" || old == "Tentamus Lab Assistant Updater.exe" {
                files.push(old);
                continue;
            }
            if !is_restore_owned_path(&old) {
                if old.starts_with("PDFRenamer/local-ocr/") && root_path.join(&old).is_file() {
                    files.push(old);
                }
                continue;
            }
            let destinations: Vec<PathBuf> = if let Some(rel_ext) =
                old.strip_prefix("Tentamus_Lab_Assistant_Extension/")
            {
                extension_tx
                    .as_ref()
                    .map(|t| {
                        t.targets
                            .iter()
                            .filter_map(|tgt| checked_child_path(tgt, rel_ext).ok())
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                vec![checked_child_path(&root_path, &old)?]
            };
            for p in destinations {
                if p.is_file() {
                    remember(&p, &mut journal)?;
                    clear_readonly_if_exists(&p);
                    fs::remove_file(&p)?;
                }
            }
        }

        if let Some(recorded_desktop) = receipt.desktop_launcher.as_deref() {
            let desktop = get_desktop_directory()?;
            let desktop_exe = desktop.join("Tentamus Lab Assistant.exe");
            ensure!(
                eq_path(&desktop_exe, Path::new(recorded_desktop)),
                "Desktop location changed. Run Setup to repair the launcher."
            );
            remember(&desktop_exe, &mut journal)?;
            let launcher = root_path.join("Tentamus Lab Assistant Launcher.exe");
            clear_readonly_if_exists(&desktop_exe);
            fs::copy(&launcher, &desktop_exe)?;
            set_visible_archive(&desktop_exe);
            let (_, sha) = sha256_file(&desktop_exe)?;
            receipt.desktop_launcher_sha256 = Some(sha);
        }

        remember(&receipt_path, &mut journal)?;
        receipt.files = files;
        receipt.version = manifest.version.clone();
        write_json_pretty(&receipt_path, &receipt)?;
        if let Some(tx) = &extension_tx {
            complete_tentamus_extension_update(tx, is_rollback);
        }

        if let Some(loc) = read_reg_string(HKEY_CURRENT_USER, UNINSTALL_REG_KEY, "InstallLocation") {
            if eq_path(Path::new(&loc), &root_path) {
                let _ = write_hkcu_string(UNINSTALL_REG_KEY, "DisplayVersion", &manifest.version);
            }
        }
        Ok(())
    })();

    if let Err(err) = res {
        if let Some(tx) = &extension_tx {
            undo_tentamus_extension_update(tx);
        }
        for entry in journal.iter().rev() {
            if let Some(backup) = &entry.backup {
                clear_readonly_if_exists(&entry.path);
                let _ = fs::copy(backup, &entry.path);
            } else if entry.path.is_file() {
                clear_readonly_if_exists(&entry.path);
                let _ = fs::remove_file(&entry.path);
            }
        }
        let _ = fs::remove_dir_all(&temp_dir);
        return Err(err);
    }

    let _ = fs::remove_dir_all(&temp_dir);
    Ok(())
}

// ---------------------------------------------------------------------------
// Comprehensive unit & integration tests (port of setup-installer.ps1 + more)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "tentamus-installer-test-{name}-{}",
                uuid::Uuid::new_v4().simple()
            ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_fixture(root: &Path, rel: &str, text: &str) {
        let p = checked_child_path(root, rel).unwrap();
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    fn build_manifest(source: &Path, version: &str) {
        let all = collect_files_recursive(source).unwrap();
        let mut files = Vec::new();
        for p in all {
            if p.file_name().and_then(|n| n.to_str()) == Some("package-manifest.json") {
                continue;
            }
            let rel = p
                .strip_prefix(source)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let (bytes, sha256) = sha256_file(&p).unwrap();
            let install = !rel.ends_with(".ps1") && !rel.ends_with(".sample");
            files.push(ManifestFile {
                path: rel,
                bytes,
                sha256,
                install,
            });
        }
        let manifest = PackageManifest {
            version: version.to_string(),
            edition: "Full".to_string(),
            webview2_mode: "bundled".to_string(),
            files,
        };
        write_json_pretty(&source.join("package-manifest.json"), &manifest).unwrap();
    }

    fn make_base_payload(source: &Path, version: &str) {
        write_fixture(source, "Tentamus Lab Assistant.exe", "synthetic-executable");
        write_fixture(source, "Tentamus Lab Assistant Launcher.exe", "synthetic-launcher");
        write_fixture(source, "PDFRenamer/pdfium.dll", "synthetic-pdfium");
        write_fixture(source, "PDFRenamer/tesseract-ocr/tesseract.exe", "synthetic-ocr");
        write_fixture(source, "PDFRenamer/rules.json", r#"{"factory":true}"#);
        write_fixture(
            source,
            "Tentamus_Lab_Assistant_Extension/manifest.json",
            r#"{"manifest_version":3,"name":"Tentamus Lab Assistant","version":"4.20.0","content_scripts":[{"matches":["https://*.arito.vn/*"],"js":["arito_hook.js","m1a_dkkn.js"]}]}"#,
        );
        write_fixture(source, "config.ini.sample", "TemplateFolder=TEST\n");
        build_manifest(source, version);
    }

    #[test]
    fn pure_rust_setup_handles_upgrade_locks_migration_corruption_and_uninstall() {
        let temp = TempRoot::new("suite");
        let source = temp.0.join("payload");
        make_base_payload(&source, "4.20.0");

        // 1. Upgrade preserves user config/rules/unreceipted bat and archives legacy files.
        let upgrade_dir = temp.0.join("upgrade");
        write_fixture(&upgrade_dir, "config.ini", "USER CONFIG PRESERVED");
        write_fixture(&upgrade_dir, "PDFRenamer/rules.json", "USER RULES PRESERVED");
        let retired = "PDFRenamer/tesseract-ocr/libjbig-0.dll";
        let custom = "PDFRenamer/tesseract-ocr/user.dll";
        for legacy in ["setup.ps1", "config.ini.sample", "1_Chay_Cai_Dat.bat", "my-note.bat", retired, custom] {
            write_fixture(&upgrade_dir, legacy, "OLD FILE");
        }
        write_fixture(
            &upgrade_dir,
            "VietNQ_Arito_Extension/manifest.json",
            r#"{"version":"4.8.2"}"#,
        );
        write_json_pretty(
            &upgrade_dir.join("installed-files.json"),
            &json!({
                "version": "4.8.2",
                "installDirectory": upgrade_dir.to_string_lossy(),
                "files": ["setup.ps1", "config.ini.sample", "1_Chay_Cai_Dat.bat", "VietNQ_Arito_Extension/manifest.json", retired]
            }),
        )
        .unwrap();

        let log_up = temp.0.join("upgrade.log");
        run_install(&InstallOptions {
            source_dir: source.clone(),
            install_dir: upgrade_dir.clone(),
            previous_dir: None,
            log_path: log_up.clone(),
            no_launch: true,
            no_integration: true,
            skip_webview2: true,
        })
        .unwrap();

        assert_eq!(
            fs::read_to_string(upgrade_dir.join("config.ini")).unwrap(),
            "USER CONFIG PRESERVED"
        );
        assert_eq!(
            fs::read_to_string(upgrade_dir.join("PDFRenamer/rules.json")).unwrap(),
            "USER RULES PRESERVED"
        );
        assert!(upgrade_dir.join("my-note.bat").is_file());
        assert!(upgrade_dir.join(custom).is_file());
        for archived in ["setup.ps1", "1_Chay_Cai_Dat.bat", "config.ini.sample", retired] {
            assert!(!upgrade_dir.join(archived).exists());
        }
        assert!(!upgrade_dir.join("VietNQ_Arito_Extension").exists());
        assert!(upgrade_dir
            .join("Tentamus_Lab_Assistant_Extension/manifest.json")
            .is_file());
        assert!(fs::read_to_string(&log_up).unwrap().contains("SUCCESS:"));

        // 2. Uninstall removes program files & receipt while preserving config.ini and rules.json.
        run_uninstall(&upgrade_dir).unwrap();
        assert!(!upgrade_dir.join("Tentamus Lab Assistant.exe").exists());
        assert!(!upgrade_dir.join("installed-files.json").exists());
        assert_eq!(
            fs::read_to_string(upgrade_dir.join("config.ini")).unwrap(),
            "USER CONFIG PRESERVED"
        );
        assert_eq!(
            fs::read_to_string(upgrade_dir.join("PDFRenamer/rules.json")).unwrap(),
            "USER RULES PRESERVED"
        );

        // 3. Locked destination file fails cleanly without overwriting existing EXE.
        let locked_dir = temp.0.join("locked");
        let locked_exe = locked_dir.join("Tentamus Lab Assistant.exe");
        write_fixture(&locked_dir, "Tentamus Lab Assistant.exe", "OLD EXECUTABLE");
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _guard = OpenOptions::new()
                .read(true)
                .share_mode(0) // exclusive lock
                .open(&locked_exe)
                .unwrap();
            let err = run_install(&InstallOptions {
                source_dir: source.clone(),
                install_dir: locked_dir.clone(),
                previous_dir: None,
                log_path: temp.0.join("locked.log"),
                no_launch: true,
                no_integration: true,
                skip_webview2: true,
            });
            assert!(err.is_err());
        }
        assert_eq!(fs::read_to_string(&locked_exe).unwrap(), "OLD EXECUTABLE");

        // 4. Unicode folder with spaces migrates previous config & rules.
        let prev_dir = temp.0.join("previous");
        write_fixture(&prev_dir, "VietNQFileBridge.exe", "OLD");
        write_fixture(&prev_dir, "config.ini", "MIGRATED CONFIG");
        write_fixture(&prev_dir, "PDFRenamer/rules.json", "MIGRATED RULES");
        let chosen_dir = temp.0.join("chosen folder - thử");
        run_install(&InstallOptions {
            source_dir: source.clone(),
            install_dir: chosen_dir.clone(),
            previous_dir: Some(prev_dir),
            log_path: temp.0.join("chosen.log"),
            no_launch: true,
            no_integration: true,
            skip_webview2: true,
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(chosen_dir.join("config.ini")).unwrap(),
            "MIGRATED CONFIG"
        );
        assert_eq!(
            fs::read_to_string(chosen_dir.join("PDFRenamer/rules.json")).unwrap(),
            "MIGRATED RULES"
        );

        // 5. Desktop launcher replaces hidden/readonly file and writes install-location.json.
        let redirected_desktop = temp.0.join("OneDrive - test/Desktop with spaces");
        fs::create_dir_all(&redirected_desktop).unwrap();
        let desktop_exe = redirected_desktop.join("Tentamus Lab Assistant.exe");
        fs::write(&desktop_exe, "OLD HIDDEN LAUNCHER").unwrap();
        let mut perms = fs::metadata(&desktop_exe).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&desktop_exe, perms).unwrap();
        let loc_json = temp.0.join("desktop-pointer/install-location.json");
        let desk_res =
            install_desktop_launcher(&chosen_dir, Some(&redirected_desktop), Some(&loc_json))
                .unwrap();
        assert_eq!(
            sha256_file(&desk_res.path).unwrap().1,
            sha256_file(&chosen_dir.join("Tentamus Lab Assistant Launcher.exe"))
                .unwrap()
                .1
        );
        let meta = fs::metadata(&desk_res.path).unwrap();
        assert!(!meta.permissions().readonly());
        assert_eq!(
            meta.file_attributes() & 0x2, // FILE_ATTRIBUTE_HIDDEN
            0
        );
        let loc_val: Value = read_json_strip_bom(&loc_json).unwrap();
        assert_eq!(
            loc_val["installDirectory"].as_str().unwrap(),
            canonical_or_normalized(&chosen_dir).to_string_lossy()
        );

        // 6. Corrupt source file is rejected before modifying destination.
        write_fixture(&source, "Tentamus Lab Assistant.exe", "tampered");
        let corrupt_dir = temp.0.join("corrupt");
        let corrupt_res = run_install(&InstallOptions {
            source_dir: source,
            install_dir: corrupt_dir.clone(),
            previous_dir: None,
            log_path: temp.0.join("corrupt.log"),
            no_launch: true,
            no_integration: true,
            skip_webview2: true,
        });
        assert!(corrupt_res.is_err());
        assert!(!corrupt_dir.join("Tentamus Lab Assistant.exe").exists());
    }

    #[test]
    fn extension_discovery_and_atomic_key_preservation_work() {
        let temp = TempRoot::new("ext");
        let src_ext = temp.0.join("src-ext");
        write_fixture(
            &src_ext,
            "manifest.json",
            r#"{"manifest_version":3,"name":"Tentamus Lab Assistant","version":"4.20.0","content_scripts":[{"matches":["https://*.arito.vn/*"],"js":["arito_hook.js","m1a_dkkn.js"]}]}"#,
        );
        write_fixture(&src_ext, "arito_hook.js", "// hook v4.20");
        write_fixture(&src_ext, "m1a_dkkn.js", "// m1a v4.20");

        let user_data = temp.0.join("ChromeUserData");
        let existing_ext = temp.0.join("registered-ext/Tentamus_Lab_Assistant_Extension");
        write_fixture(
            &existing_ext,
            "manifest.json",
            r#"{"manifest_version":3,"name":"VietNQ Arito Tool","key":"PRESERVED_KEY_123","version":"4.0.0","content_scripts":[{"matches":["https://*.arito.vn/*"],"js":["arito_hook.js","m1a_dkkn.js"]}]}"#,
        );
        write_fixture(
            &user_data,
            "Default/Preferences",
            &serde_json::to_string(&json!({
                "extensions": {
                    "settings": {
                        "ext1": {
                            "location": 4,
                            "path": existing_ext.to_string_lossy()
                        }
                    }
                }
            }))
            .unwrap(),
        );

        let discovered = discover_extension_paths(Some(std::slice::from_ref(&user_data)));
        assert_eq!(discovered, vec![normalize_dir(&existing_ext)]);

        let tx = update_tentamus_extension(&src_ext, &discovered, &temp.0.join("ext-bak")).unwrap();
        complete_tentamus_extension_update(&tx, false);
        let updated_manifest: Value =
            read_json_strip_bom(&existing_ext.join("manifest.json")).unwrap();
        assert_eq!(updated_manifest["key"].as_str(), Some("PRESERVED_KEY_123"));
        assert_eq!(updated_manifest["version"].as_str(), Some("4.20.0"));

        // Refuses to overwrite third-party extension
        let foreign_ext = temp.0.join("foreign-ext");
        write_fixture(
            &foreign_ext,
            "manifest.json",
            r#"{"manifest_version":3,"name":"Unrelated Extension","version":"1.0.0"}"#,
        );
        let refuse = update_tentamus_extension(&src_ext, &[foreign_ext], &temp.0.join("ext-bak-2"));
        assert!(refuse.is_err());
    }

    #[test]
    fn eq_path_handles_case_trailing_slashes_and_dot_segments() {
        let temp = TempRoot::new("eq");
        let dir = temp.0.join("Tentamus Lab Assistant");
        fs::create_dir_all(&dir).unwrap();
        let upper = PathBuf::from(dir.to_string_lossy().to_ascii_uppercase());
        let dotted = dir.join(".").join("sub").join("..");
        assert!(eq_path(&dir, &upper));
        assert!(eq_path(&dir, &dotted));
    }
}
