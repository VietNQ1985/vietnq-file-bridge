//! WebView2 host on the tray's STA UI thread. The existing localhost API stays
//! available to Chrome/Edge and the standalone window uses the very same UI.
#[path = "lingua.rs"]
mod lingua;
use crate::{config, win_fs};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};
use webview2_com::{
    take_pwstr, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DownloadStartingEventHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, WebMessageReceivedEventHandler,
};
use windows::{
    core::{Interface, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        System::{LibraryLoader::GetModuleHandleW, WinRT::EventRegistrationToken},
        UI::{Input::KeyboardAndMouse::ReleaseCapture, WindowsAndMessaging::*},
    },
};

pub const WM_OPEN_DESKTOP: u32 = WM_APP + 20;
pub const WM_DESKTOP_ERROR: u32 = WM_APP + 21;
static DISPATCHER: AtomicIsize = AtomicIsize::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static VISIBLE: AtomicBool = AtomicBool::new(false);
static ERROR: Mutex<String> = Mutex::new(String::new());

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum View {
    Current,
    Rename,
    Search,
    RawObs,
    Settings,
    Extension,
    M1a,
    Tool,
    Sign,
    Merge,
    Records,
    Explorer,
}
impl View {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "current" | "" => Ok(Self::Current),
            "rename" => Ok(Self::Rename),
            "search" => Ok(Self::Search),
            "rawobs" => Ok(Self::RawObs),
            "settings" => Ok(Self::Settings),
            "ext" => Ok(Self::Extension),
            "m1a" => Ok(Self::M1a),
            "tool" => Ok(Self::Tool),
            "sign" => Ok(Self::Sign),
            "merge" => Ok(Self::Merge),
            "records" => Ok(Self::Records),
            "explorer" => Ok(Self::Explorer),
            _ => Err("Màn hình EXE không hợp lệ.".into()),
        }
    }
    pub fn from_message(value: usize) -> Self {
        [
            Self::Current,
            Self::Rename,
            Self::Search,
            Self::RawObs,
            Self::Settings,
            Self::Extension,
            Self::M1a,
            Self::Tool,
            Self::Sign,
            Self::Merge,
            Self::Records,
            Self::Explorer,
        ]
        .get(value)
        .copied()
        .unwrap_or(Self::Current)
    }
    fn query(self) -> &'static str {
        match self {
            Self::Current => "",
            Self::Rename => "?tab=rename",
            Self::Records => "?tab=records",
            Self::Search => "?tab=search",
            Self::Explorer => "?tab=explorer",
            Self::RawObs => "?tab=rawobs",
            Self::Settings => "?tab=settings",
            Self::Extension => "?tab=settings&sub=ext",
            Self::M1a => "?tab=m1a&sync=1",
            Self::Tool => "?tab=tool",
            Self::Sign => "?tab=sign",
            Self::Merge => "?tab=merge",
        }
    }
    fn script(self) -> String {
        let tab = match self {
            Self::Current => return String::new(),
            Self::Rename | Self::Sign | Self::Merge | Self::Records => "esign",
            Self::Search => "search",
            Self::Explorer => "explorer",
            Self::RawObs => "rawobs",
            Self::Settings | Self::Extension => "settings",
            Self::M1a => "m1a",
            Self::Tool => "tool",
        };
        let mut script =
            format!("document.querySelector('.tab-btn[data-tab=\"{tab}\"]')?.click();");
        let sub = match self {
            Self::Rename => Some("rename"),
            Self::Records => Some("records"),
            Self::Merge => Some("merge"),
            Self::Sign => Some("sign"),
            _ => None,
        };
        if let Some(sub) = sub {
            script +=
                &format!("document.querySelector('.pdf-sub-btn[data-pdfsub=\"{sub}\"]')?.click();");
        }
        if self == Self::Extension {
            script += "if(typeof switchSettingsTab==='function')switchSettingsTab('ext');";
        }
        script
    }
}

struct WindowState {
    hwnd: HWND,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    pending: View,
}
thread_local! { static WINDOW: RefCell<Option<WindowState>> = const { RefCell::new(None) }; }

pub fn register_dispatcher(hwnd: HWND) {
    DISPATCHER.store(hwnd.0 as isize, Ordering::Release);
}
pub fn open(view: View) -> Result<(), String> {
    let hwnd = DISPATCHER.load(Ordering::Acquire);
    if hwnd == 0 {
        return Err("Cửa sổ EXE đang khởi động. Hãy thử lại.".into());
    }
    unsafe {
        PostMessageW(
            HWND(hwnd as *mut _),
            WM_OPEN_DESKTOP,
            WPARAM(view as usize),
            LPARAM(0),
        )
        .map_err(|e| e.to_string())
    }
}
pub fn runtime_version() -> Option<String> {
    unsafe {
        let mut version = PWSTR::null();
        GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version).ok()?;
        Some(take_pwstr(version))
    }
}
pub fn status() -> Value {
    json!({"ok":true,"engine":"webview2","ready":READY.load(Ordering::Acquire),"visible":VISIBLE.load(Ordering::Acquire),"runtimeVersion":runtime_version(),"error":ERROR.lock().clone()})
}
fn fail(error: impl ToString) {
    *ERROR.lock() = error.to_string();
    READY.store(false, Ordering::Release);
    let hwnd = DISPATCHER.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(HWND(hwnd as *mut _), WM_DESKTOP_ERROR, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn show_error() {
    let message=format!("Không mở được giao diện WebView2: {}\n\nChạy lại bộ cài để kiểm tra Microsoft WebView2 Runtime. Bridge và tiện ích Chrome/Edge vẫn hoạt động qua 127.0.0.1:{}.",ERROR.lock(),config::PORT);
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(win_fs::to_wide(&message).as_ptr()),
            PCWSTR(win_fs::to_wide("Tentamus Lab Assistant").as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}
fn origin() -> String {
    format!("http://127.0.0.1:{}/", config::PORT)
}
fn local_url(url: &str) -> bool {
    url.starts_with(&origin())
}
fn external_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

// An explicit request from the tray, a second EXE instance, or Arito should
// restore the existing window in front. Detach input queues immediately.
unsafe fn activate_once(hwnd: HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    let _ = SetWindowPos(
        hwnd,
        HWND_TOP,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    if !SetForegroundWindow(hwnd).as_bool() {
        let current = GetCurrentThreadId();
        let foreground = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let attached = foreground != 0
            && foreground != current
            && AttachThreadInput(current, foreground, true).as_bool();
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(current, foreground, false);
        }
    }
}

pub fn show(view: View) { start_window(view,true); }
pub fn start_lingua_background() {
    if config::read_ini("LinguaBackground")=="1" && runtime_version().is_some() {
        start_window(View::Current,false);
    }
}
fn start_window(view: View, visible:bool) {
    let existing = WINDOW.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|state| (state.hwnd, state.webview.clone(), state.controller.clone()))
    });
    if let Some((hwnd, webview, controller)) = existing {
        WINDOW.with(|slot| {
            if let Some(state) = slot.borrow_mut().as_mut() {
                if view != View::Current {
                    state.pending = view;
                }
            }
        });
        unsafe {
            if let Some(webview) = &webview {
                close_download_dialog(webview);
            }
            let _ = ShowWindow(
                hwnd,
                if IsIconic(hwnd).as_bool() {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            if let Some(controller) = controller {
                let _ = controller.SetIsVisible(true);
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
            activate_once(hwnd);
            if READY.load(Ordering::Acquire) {
                if let Some(webview) = webview {
                    execute_view(&webview, view);
                }
            }
        }
        VISIBLE.store(true, Ordering::Release);
        return;
    }
    if runtime_version().is_none() {
        fail("Thiếu Microsoft Edge WebView2 Runtime.");
        return;
    }
    unsafe {
        let class = win_fs::to_wide("VietNQFileBridgeWebView");
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: crate::tray::create_app_icon(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let title = win_fs::to_wide(&format!(
            "Tentamus Lab Assistant v{}{}",
            config::APP_VERSION, if config::LOCAL_PREVIEW { " · Explorer Local" } else { "" }
        ));
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1600,
            1000,
            None,
            None,
            instance,
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(error) => {
                fail(error);
                return;
            }
        };
        WINDOW.with(|slot| {
            *slot.borrow_mut() = Some(WindowState {
                hwnd,
                controller: None,
                webview: None,
                pending: view,
            })
        });
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            activate_once(hwnd);
            VISIBLE.store(true, Ordering::Release);
        }
        let folder = config::base_dir().join("WebView2Data");
        if let Err(error) = std::fs::create_dir_all(&folder) {
            fail(error);
            return;
        }
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |status, environment| {
                let result = (|| -> windows::core::Result<()> {
                    status?;
                    let environment = environment.ok_or_else(windows::core::Error::from_win32)?;
                    let env = environment.clone();
                    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |status, controller| {
                            let result = (|| -> windows::core::Result<()> {
                                status?;
                                let controller =
                                    controller.ok_or_else(windows::core::Error::from_win32)?;
                                setup(hwnd, controller, env.clone())
                            })();
                            if let Err(error) = result {
                                fail(error);
                            }
                            Ok(())
                        },
                    ));
                    environment.CreateCoreWebView2Controller(hwnd, &handler)
                })();
                if let Err(error) = result {
                    fail(error);
                }
                Ok(())
            },
        ));
        if let Err(error) = CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(win_fs::to_wide(&folder.to_string_lossy()).as_ptr()),
            None,
            &handler,
        ) {
            fail(error);
        }
    }
}
pub fn is_window_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "win:minimize" | "win:toggleMaximize" | "win:close" | "win:drag" | "win:queryState"
    )
}

unsafe fn notify_window_state(hwnd: HWND) {
    let maximized = IsZoomed(hwnd).as_bool();
    let webview = WINDOW.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|state| state.webview.clone())
    });
    if let Some(webview) = webview {
        let script = format!("window.TentamusWindow?.onState?.({maximized});");
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = webview.ExecuteScript(PCWSTR(win_fs::to_wide(&script).as_ptr()), &handler);
    }
}

unsafe fn handle_window_command(hwnd: HWND, cmd: &str) {
    if !is_window_command(cmd) {
        return;
    }
    match cmd {
        "win:minimize" => {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
        "win:toggleMaximize" => {
            let target = if IsZoomed(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            };
            let _ = ShowWindow(hwnd, target);
        }
        "win:close" => {
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        "win:drag" => {
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
        }
        "win:queryState" => {
            notify_window_state(hwnd);
        }
        _ => {}
    }
}

unsafe fn execute_view(webview: &ICoreWebView2, view: View) {
    let script = view.script();
    if script.is_empty() {
        return;
    }
    let handler = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    let _ = webview.ExecuteScript(PCWSTR(win_fs::to_wide(&script).as_ptr()), &handler);
}
unsafe fn close_download_dialog(webview: &ICoreWebView2) {
    if let Ok(downloads) = webview.cast::<ICoreWebView2_9>() {
        let _ = downloads.CloseDefaultDownloadDialog();
    }
}
unsafe fn setup(hwnd: HWND, controller: ICoreWebView2Controller, env: ICoreWebView2Environment) -> windows::core::Result<()> {
    let webview = controller.CoreWebView2()?;
    let settings = webview.Settings()?;
    settings.SetAreDevToolsEnabled(false)?;
    settings.SetIsStatusBarEnabled(false)?;
    let _ = settings.SetIsWebMessageEnabled(true);
    let mut token = EventRegistrationToken::default();
    let msg_hwnd = hwnd;
    let web_message = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut source = PWSTR::null();
            if args.Source(&mut source).is_ok() {
                let src = take_pwstr(source);
                if local_url(&src) {
                    let mut msg = PWSTR::null();
                    if args.TryGetWebMessageAsString(&mut msg).is_ok() {
                        let cmd = take_pwstr(msg);
                        if let Some(message) = cmd.strip_prefix("lingua:") {
                            lingua::command(msg_hwnd, &env, message)?;
                        } else {
                            handle_window_command(msg_hwnd, cmd.trim());
                        }
                    }
                }
            }
        }
        Ok(())
    }));
    let _ = webview.add_WebMessageReceived(&web_message, &mut token);
    if let Ok(downloads) = webview.cast::<ICoreWebView2_4>() {
        let handler = DownloadStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                // Exports keep WebView2's normal Downloads destination, without
                // a browser flyout covering the v13 toolbar or surviving hide.
                // Do not cancel the download or change any browser preference.
                let mut value = PWSTR::null();
                args.ResultFilePath(&mut value)?;
                let path = std::path::PathBuf::from(take_pwstr(value));
                if path.exists() {
                    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                    let extension = path
                        .extension()
                        .map(|s| format!(".{}", s.to_string_lossy()))
                        .unwrap_or_default();
                    for index in 1..10000 {
                        let candidate = path.with_file_name(format!("{stem} ({index}){extension}"));
                        if !candidate.exists() {
                            args.SetResultFilePath(PCWSTR(
                                win_fs::to_wide(&candidate.to_string_lossy()).as_ptr(),
                            ))?;
                            break;
                        }
                    }
                }
                args.SetHandled(true)?;
            }
            Ok(())
        }));
        downloads.add_DownloadStarting(&handler, &mut token)?;
    }
    let navigation = NavigationStartingEventHandler::create(Box::new(|_, args| {
        lingua::hide();
        if let Some(args) = args {
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            if !local_url(&uri) && uri != "about:blank" {
                args.SetCancel(true)?;
                if external_url(&uri) {
                    win_fs::open_without_zone_warning(&uri);
                }
            }
        }
        Ok(())
    }));
    webview.add_NavigationStarting(&navigation, &mut token)?;
    let popup = NewWindowRequestedEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args {
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            // Let WebView2 host local/blob previews in its native popup. In
            // particular a blob URL cannot be opened by the system browser.
            if local_url(&uri) || uri.starts_with(&format!("blob:{}", origin())) {
                return Ok(());
            }
            args.SetHandled(true)?;
            // Existing file/external-link buttons keep their normal browser behavior.
            if external_url(&uri) {
                win_fs::open_without_zone_warning(&uri);
            }
        }
        Ok(())
    }));
    webview.add_NewWindowRequested(&popup, &mut token)?;
    let complete = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
        let mut success = windows::Win32::Foundation::BOOL::default();
        if let Some(args) = args {
            args.IsSuccess(&mut success)?;
        }
        READY.store(success.as_bool(), Ordering::Release);
        if success.as_bool() {
            ERROR.lock().clear();
            let pending = WINDOW.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .map_or(View::Current, |state| state.pending)
            });
            if let Some(webview) = sender {
                execute_view(&webview, pending);
            }
            notify_window_state(hwnd);
        } else {
            *ERROR.lock() = "Không tải được giao diện localhost. Hãy mở lại EXE.".into();
        }
        Ok(())
    }));
    webview.add_NavigationCompleted(&complete, &mut token)?;
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds)?;
    controller.SetBounds(bounds)?;
    controller.SetIsVisible(VISIBLE.load(Ordering::Acquire))?;
    let view = WINDOW.with(|slot| {
        let mut slot = slot.borrow_mut();
        let state = slot.as_mut().unwrap();
        state.controller = Some(controller);
        state.webview = Some(webview.clone());
        state.pending
    });
    webview.Navigate(PCWSTR(
        win_fs::to_wide(&format!("{}{}", origin(), view.query())).as_ptr(),
    ))
}
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if lingua::handle_event(hwnd,message,wparam.0){return LRESULT(0);}
    match message {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                if IsZoomed(hwnd).as_bool() {
                    let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                        params.rgrc[0] = mi.rcWork;
                    }
                } else {
                    let pad = GetSystemMetrics(SM_CXPADDEDBORDER);
                    let cx = GetSystemMetrics(SM_CXSIZEFRAME) + pad;
                    let cy = GetSystemMetrics(SM_CYSIZEFRAME) + pad;
                    params.rgrc[0].left += cx;
                    params.rgrc[0].right -= cx;
                    params.rgrc[0].bottom -= cy;
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_DPICHANGED => {
            // Keep the native frame and WebView correctly sized when the
            // user drags the Arito companion window between DPI scales.
            let rect = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            LRESULT(0)
        }
        WM_CLOSE => {
            let webview = WINDOW.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|state| state.webview.clone())
            });
            if let Some(webview) = webview {
                close_download_dialog(&webview);
            }
            let controller = WINDOW.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|state| state.controller.clone())
            });
            if let Some(controller) = controller {
                let _ = controller.SetIsVisible(false);
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            VISIBLE.store(false, Ordering::Release);
            LRESULT(0)
        }
        WM_SIZE | WM_MOVE => {
            let controller = WINDOW.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|state| state.controller.clone())
            });
            if let Some(controller) = controller {
                let mut bounds = RECT::default();
                let _ = GetClientRect(hwnd, &mut bounds);
                let _ = controller.SetBounds(bounds);
                let _ = controller.NotifyParentWindowPositionChanged();
            }
            if message == WM_SIZE {
                notify_window_state(hwnd);
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            let controller = WINDOW.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|state| state.controller.clone())
            });
            if let Some(controller) = controller {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            info.ptMinTrackSize.x = 1000;
            info.ptMinTrackSize.y = 700;
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
pub fn shutdown() {
    unsafe { lingua::close(); }
    DISPATCHER.store(0, Ordering::Release);
    let state = WINDOW.with(|slot| slot.borrow_mut().take());
    if let Some(state) = state {
        unsafe {
            if let Some(controller) = state.controller {
                let _ = controller.Close();
            }
            let _ = DestroyWindow(state.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_only_navigates_to_local_ui() {
        assert!(local_url(&format!("http://127.0.0.1:{}/?tab=rename",config::PORT)));
        for uri in [
            "http://127.0.0.1:47892.evil.test/",
            "http://127.0.0.1:478920/",
            "file:///C:/x",
            "javascript:alert(1)",
        ] {
            assert!(!local_url(uri));
        }
        assert!(View::parse("javascript:alert(1)").is_err());
        assert!(View::Rename.script().contains("data-pdfsub=\"rename\""));
        assert!(is_window_command("win:minimize"));
        assert!(is_window_command("win:toggleMaximize"));
        assert!(is_window_command("win:close"));
        assert!(is_window_command("win:drag"));
        assert!(is_window_command("win:queryState"));
        assert!(!is_window_command("win:exec"));
        assert!(!is_window_command(""));
    }
}
