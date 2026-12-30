use crate::{config, desktop, updater, win_fs};
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, HICON,
    LR_DEFAULTCOLOR, LoadIconW, MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MessageBoxW, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage,
    WINDOW_EX_STYLE, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WM_USER, WNDCLASSW,
    WS_OVERLAPPED, IDI_APPLICATION,
};

static TENTAMUS_ICON_PNG: &[u8] = include_bytes!("../extension/icon128.png");

const WM_TRAYICON: u32 = WM_USER + 1;
const ID_OPEN_SETTINGS: usize = 1001;
const ID_INSTALL_EXT: usize = 1002;
const ID_CHECK_UPDATE: usize = 1003;
const ID_AUTOSTART: usize = 1004;
const ID_OPEN_DIR: usize = 1005;
const ID_EXIT: usize = 1006;

fn copy_wstr_fixed(dst: &mut [u16], s: &str) {
    let w = win_fs::to_wide(s);
    let n = w.len().min(dst.len());
    dst[..n].copy_from_slice(&w[..n]);
    if n == dst.len() && !dst.is_empty() {
        dst[dst.len() - 1] = 0;
    }
}

pub(crate) fn create_app_icon() -> HICON {
    unsafe {
        if let Ok(module) = GetModuleHandleW(None) {
            if let Ok(icon) = LoadIconW(module, PCWSTR(1usize as *const u16)) {
                return icon;
            }
        }
        CreateIconFromResourceEx(TENTAMUS_ICON_PNG, true, 0x00030000, 32, 32, LR_DEFAULTCOLOR)
            .unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default())
    }
}
pub fn open_main_app() {
    let _ = desktop::open(desktop::View::Current);
}

pub fn open_settings_page() {
    let _ = desktop::open(desktop::View::Settings);
}

pub fn open_install_ext_guide() {
    let ext_dir = config::base_dir().join("Tentamus_Lab_Assistant_Extension");
    let ext_str = ext_dir.to_string_lossy().into_owned();
    win_fs::copy_to_clipboard(&ext_str);
    let _ = desktop::open(desktop::View::Extension);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        desktop::WM_OPEN_DESKTOP => {
            desktop::show(desktop::View::from_message(wparam.0));
            LRESULT(0)
        }
        desktop::WM_DESKTOP_ERROR => {
            desktop::show_error();
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lparam.0 & 0xffff) as u32;
            if ev == WM_LBUTTONDBLCLK {
                open_main_app();
            } else if ev == WM_RBUTTONUP {
                if let Ok(hmenu) = CreatePopupMenu() {
                    let title = win_fs::to_wide(&format!(
                        "Tentamus Lab Assistant v{} · VietNQ",
                        config::APP_VERSION
                    ));
                    let m_cfg = win_fs::to_wide("Cấu hình (Folder mẫu, Gemini, 3 Prompt, Update)...");
                    let m_ext = win_fs::to_wide("Cài Extension Chrome/Edge (Hướng dẫn 3 bước)...");
                    let m_upd = win_fs::to_wide("Kiểm tra bản cập nhật (GitHub)...");
                    let m_auto = win_fs::to_wide("Tự khởi động cùng Windows");
                    let m_dir = win_fs::to_wide("Mở thư mục Tentamus Lab Assistant");
                    let m_exit = win_fs::to_wide("Thoát");

                    let _ = AppendMenuW(hmenu, MF_STRING | MF_GRAYED, 0, PCWSTR(title.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                    let _ = AppendMenuW(hmenu, MF_STRING, ID_OPEN_SETTINGS, PCWSTR(m_cfg.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_STRING, ID_INSTALL_EXT, PCWSTR(m_ext.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_STRING, ID_CHECK_UPDATE, PCWSTR(m_upd.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                    let auto_flag = if win_fs::is_autostart_enabled() {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING | MF_UNCHECKED
                    };
                    let _ = AppendMenuW(hmenu, auto_flag, ID_AUTOSTART, PCWSTR(m_auto.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_STRING, ID_OPEN_DIR, PCWSTR(m_dir.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                    let _ = AppendMenuW(hmenu, MF_STRING, ID_EXIT, PCWSTR(m_exit.as_ptr()));

                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = TrackPopupMenu(hmenu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
                    let _ = DestroyMenu(hmenu);
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xffff;
            match cmd {
                ID_OPEN_SETTINGS => open_settings_page(),
                ID_INSTALL_EXT => open_install_ext_guide(),
                ID_CHECK_UPDATE => {
                    std::thread::spawn(|| {
                        let res = updater::check_update(true);
                        let msg = if res["ok"].as_bool().unwrap_or(false) {
                            if res["hasUpdate"].as_bool().unwrap_or(false) {
                                format!(
                                    "Có bản cập nhật mới v{} (hiện tại v{})!\nMở mục Phiên bản ứng dụng để xem changelog và chọn cập nhật.",
                                    res["latestVersion"].as_str().unwrap_or(""),
                                    config::APP_VERSION
                                )
                            } else {
                                format!("Đang dùng v{} · GitHub v{}", config::APP_VERSION, res["latestVersion"].as_str().unwrap_or(""))
                            }
                        } else {
                            res["error"]
                                .as_str()
                                .unwrap_or("Chưa cấu hình GitHub Repo.")
                                .to_string()
                        };
                        let wmsg = win_fs::to_wide(&msg);
                        let wcap = win_fs::to_wide("Kiểm tra cập nhật — Tentamus Lab Assistant");
                        unsafe {
                            MessageBoxW(HWND::default(), PCWSTR(wmsg.as_ptr()), PCWSTR(wcap.as_ptr()), MB_OK | MB_ICONINFORMATION);
                        }
                    });
                }
                ID_AUTOSTART => {
                    let cur = win_fs::is_autostart_enabled();
                    win_fs::set_autostart(!cur);
                }
                ID_OPEN_DIR => {
                    let _ = Command::new("explorer.exe")
                        .arg(config::base_dir())
                        .spawn();
                }
                ID_EXIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_tray_loop(show_on_start: bool, initial_view: desktop::View) {
    unsafe {
        use windows::Win32::{System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED}, UI::HiDpi::{SetProcessDpiAwarenessContext,DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2}};
        let com_initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(PCWSTR(win_fs::to_wide("Tentamus.LabAssistant").as_ptr()));
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name = win_fs::to_wide("VietNQFileBridgeRustTray");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPED,
            0, 0, 0, 0,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();

        let hicon = create_app_icon();
        desktop::register_dispatcher(hwnd);
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_INFO,
            uCallbackMessage: WM_TRAYICON,
            hIcon: hicon,
            ..Default::default()
        };
        copy_wstr_fixed(
            &mut nid.szTip,
            &format!("Tentamus Lab Assistant v{} — © VietNQ", config::APP_VERSION),
        );
        copy_wstr_fixed(&mut nid.szInfoTitle, &format!("Tentamus Lab Assistant v{}", config::APP_VERSION));
        copy_wstr_fixed(
            &mut nid.szInfo,
            "© 2026 VietNQ · Tentamus Vietnam. Nhấp đúp để mở ứng dụng EXE. Đóng cửa sổ vẫn giữ kết nối Arito.",
        );
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        if show_on_start { let _ = desktop::open(initial_view); } else { desktop::start_lingua_background(); }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        desktop::shutdown();
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        let _ = DestroyIcon(hicon);
        if com_initialized { CoUninitialize(); }
    }
}
