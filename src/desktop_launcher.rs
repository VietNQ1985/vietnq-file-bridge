#![windows_subsystem = "windows"]
//! Small desktop EXE: launch the installed application with its own resources.
use std::os::windows::process::CommandExt;
use std::{path::PathBuf, process::Command};
use windows::{
    core::PCWSTR,
    Win32::{
        System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        },
        UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
    },
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn registered_folder() -> Option<PathBuf> {
    unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide(r"Software\VietNQFileTool").as_ptr()),
            0,
            KEY_READ,
            &mut key,
        )
        .ok()
        .ok()?;
        let mut buffer = vec![0u8; 65536];
        let mut size = buffer.len() as u32;
        let result = RegQueryValueExW(
            key,
            PCWSTR(wide("InstallDir").as_ptr()),
            None,
            None,
            Some(buffer.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        result.ok().ok()?;
        let units: Vec<u16> = buffer[..(size as usize).min(buffer.len())]
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .take_while(|&n| n != 0)
            .collect();
        let text = String::from_utf16(&units).ok()?;
        if text.is_empty() {
            None
        } else {
            Some(PathBuf::from(text))
        }
    }
}
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.iter().any(|arg| arg == "--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let mut folders = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        if let Ok(bytes) =
            std::fs::read(local.join("VietNQFileTool-SetupLogs/install-location.json"))
        {
            let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
            if let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) {
                if let Some(folder) = value["installDirectory"].as_str() {
                    folders.push(PathBuf::from(folder));
                }
            }
        }
    }
    if let Some(folder) = registered_folder() {
        folders.push(folder);
    }
    folders.push(PathBuf::from(r"C:\Tentamus Lab Assistant"));
    folders.push(PathBuf::from(r"C:\VietNQFileTool"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        folders.push(PathBuf::from(local).join("VietNQFileTool"));
    }
    let current = std::env::current_exe().ok();
    for folder in folders {
        for filename in ["Tentamus Lab Assistant.exe", "VietNQFileBridge.exe"] {
            let exe = folder.join(filename);
            if current.as_ref() == Some(&exe) {
                continue;
            }
            if exe.is_file()
                && arguments
                    .iter()
                    .any(|argument| argument == "--print-target")
            {
                println!("{}", exe.display());
                return;
            }
            if exe.is_file()
                && current.as_ref() != Some(&exe)
                && Command::new(&exe)
                    .args(&arguments)
                    .current_dir(&folder)
                    .creation_flags(0x08000000)
                    .spawn()
                    .is_ok()
            {
                return;
            }
        }
    }
    if arguments
        .iter()
        .any(|argument| argument == "--print-target")
    {
        std::process::exit(1);
    }
    unsafe {
        let _=MessageBoxW(None,PCWSTR(wide("Không tìm thấy ứng dụng đã cài. Anh/chị chạy lại Setup để khôi phục đường dẫn ứng dụng.").as_ptr()),PCWSTR(wide("Tentamus Lab Assistant").as_ptr()),MB_OK|MB_ICONERROR);
    }
}
