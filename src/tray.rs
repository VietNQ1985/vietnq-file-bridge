use crate::{config, updater, win_fs};
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, Ellipse, GetDC, ReleaseDC, SelectObject, SetBkMode,
    SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, HICON,
    ICONINFO, LR_DEFAULTCOLOR, LoadIconW, MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_GRAYED,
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

fn create_green_v_icon() -> HICON {
    unsafe {
        if let Ok(hicon) = CreateIconFromResourceEx(
            TENTAMUS_ICON_PNG,
            true,
            0x00030000,
            32,
            32,
            LR_DEFAULTCOLOR,
        ) {
            if !hicon.is_invalid() {
                return hicon;
            }
        }
        let hdc_screen = GetDC(HWND::default());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm_color = CreateCompatibleBitmap(hdc_screen, 32, 32);
        let hbm_mask = CreateCompatibleBitmap(hdc_screen, 32, 32);
        let old_bm = SelectObject(hdc_mem, hbm_color);

        let bg_brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x005A8A1B)); // RGB(27, 138, 90)
        let border_pen = CreatePen(PS_SOLID, 2, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
        let old_br = SelectObject(hdc_mem, bg_brush);
        let old_pen = SelectObject(hdc_mem, border_pen);
        let _ = Ellipse(hdc_mem, 1, 1, 31, 31);

        SetBkMode(hdc_mem, TRANSPARENT);
        SetTextColor(hdc_mem, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
        let font_name = win_fs::to_wide("Segoe UI");
        let hfont = CreateFontW(
            20, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0,
            PCWSTR(font_name.as_ptr()),
        );
        let old_font = SelectObject(hdc_mem, hfont);
        let mut rc = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 32,
            bottom: 32,
        };
        let mut text_v = win_fs::to_wide("V");
        DrawTextW(hdc_mem, &mut text_v[..1], &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

        SelectObject(hdc_mem, old_font);
        SelectObject(hdc_mem, old_pen);
        SelectObject(hdc_mem, old_br);
        SelectObject(hdc_mem, old_bm);

        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii).unwrap_or_else(|_| {
            LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
        });

        let _ = DeleteObject(hfont);
        let _ = DeleteObject(border_pen);
        let _ = DeleteObject(bg_brush);
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(HWND::default(), hdc_screen);
        icon
    }
}

pub fn open_main_app() {
    let url = format!("http://127.0.0.1:{}/", config::PORT);
    win_fs::open_without_zone_warning(&url);
}

pub fn open_settings_page() {
    let url = format!("http://127.0.0.1:{}/?tab=settings", config::PORT);
    win_fs::open_without_zone_warning(&url);
}

pub fn open_install_ext_guide() {
    let ext_dir = config::base_dir().join("VietNQ_Arito_Extension");
    let ext_str = ext_dir.to_string_lossy().into_owned();
    win_fs::copy_to_clipboard(&ext_str);
    let url = format!("http://127.0.0.1:{}/?tab=settings&sub=ext", config::PORT);
    win_fs::open_without_zone_warning(&url);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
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
                    let m_dir = win_fs::to_wide("Mở thư mục chứa Bridge");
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
                        let res = updater::check_update();
                        let msg = if res["ok"].as_bool().unwrap_or(false) {
                            if res["hasUpdate"].as_bool().unwrap_or(false) {
                                format!(
                                    "Có bản cập nhật mới v{} (hiện tại v{})!\nMở Cấu hình -> Cập nhật để cài đặt tự động 1 click.",
                                    res["latestVersion"].as_str().unwrap_or(""),
                                    config::APP_VERSION
                                )
                            } else {
                                format!("Bạn đang dùng bản mới nhất v{}!", config::APP_VERSION)
                            }
                        } else {
                            res["error"]
                                .as_str()
                                .unwrap_or("Chưa cấu hình GitHub Repo.")
                                .to_string()
                        };
                        let wmsg = win_fs::to_wide(&msg);
                        let wcap = win_fs::to_wide("Kiểm tra cập nhật — VietNQ File Bridge");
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

pub fn run_tray_loop() {
    unsafe {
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

        let hicon = create_green_v_icon();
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
            "© 2026 VietNQ · Tentamus Vietnam. Nhấp đúp biểu tượng để mở Cấu hình.",
        );
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        let _ = DestroyIcon(hicon);
    }
}
