use super::*;
#[path = "lingua_notifications.rs"]
mod notices;
pub(super) unsafe fn handle_event(hwnd: HWND, msg: u32, key: usize) -> bool {
    if msg == WM_TIMER && key == notices::TIMER {
        notices::poll(hwnd);
        return true;
    }
    if msg == notices::ACTIVATE && key < HOME.len() {
        super::show(View::Current);
        send(key, json!({"openService":true}));
        return true;
    }
    false
}
use std::collections::{HashMap, HashSet};

const HOME: [&str; 4] = [
    "https://outlook.office.com/mail/",
    "https://web.whatsapp.com/",
    "https://teams.microsoft.com/",
    "https://chat.zalo.me/",
];

#[derive(Default)]
struct Workspace {
    views: HashMap<usize, (HWND, ICoreWebView2Controller)>,
    pending: HashSet<usize>,
    active: Option<usize>,
    bounds: RECT,
}
thread_local! {static SPACE: RefCell<Workspace> = RefCell::new(Workspace::default());}

unsafe fn send(id: usize, data: Value) {
    let main = WINDOW.with(|w| w.borrow().as_ref().and_then(|s| s.webview.clone()));
    if let Some(web) = main {
        let msg = json!({"lingua":id,"action":data["action"],"data":data}).to_string();
        let _ = web.PostWebMessageAsJson(PCWSTR(win_fs::to_wide(&msg).as_ptr()));
    }
}

unsafe fn layout() {
    let (views, active, bounds) = SPACE.with(|s| {
        let s = s.borrow();
        (s.views.clone(), s.active, s.bounds)
    });
    for (key, (host, view)) in views {
        let show = Some(key) == active;
        if show {
            let width = bounds.right - bounds.left;
            let height = bounds.bottom - bounds.top;
            let _ = SetWindowPos(
                host,
                HWND_TOP,
                bounds.left,
                bounds.top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = view.SetBounds(RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            });
            let _ = view.NotifyParentWindowPositionChanged();
        }
        if !show {
            let _ = ShowWindow(host, SW_HIDE);
        }
        let _ = view.SetIsVisible(show);
    }
}

pub(super) unsafe fn hide() {
    SPACE.with(|s| s.borrow_mut().active = None);
    layout();
}

pub(super) unsafe fn close() {
    let old = SPACE.with(|s| s.take());
    for (host, view) in old.views.into_values() {
        let _ = view.Close();
        let _ = DestroyWindow(host);
    }
}

unsafe fn init(id: usize, host: HWND, ctrl: ICoreWebView2Controller) -> windows::core::Result<()> {
    ctrl.SetIsVisible(false)?;
    // A background service still needs a desktop layout for its navigation badges.
    ctrl.SetBounds(RECT {
        left: 0,
        top: 0,
        right: 1250,
        bottom: 850,
    })?;
    ctrl.SetZoomFactor(0.8)?;
    let web = ctrl.CoreWebView2()?;
    web.Settings()?.SetIsWebMessageEnabled(false)?;
    let mut token = EventRegistrationToken::default();
    let guard = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            let host = url
                .strip_prefix("https://")
                .and_then(|u| u.split('/').next())
                .unwrap_or("");
            let allowed = if id == 3 {
                host == "zalo.me" || host.ends_with(".zalo.me") || host.ends_with(".zaloapp.com")
            } else if id == 1 {
                host == "web.whatsapp.com"
            } else {
                [
                    "microsoft.com",
                    "microsoftonline.com",
                    "office.com",
                    "office365.com",
                    "live.com",
                    "cloud.microsoft",
                    "msauth.net",
                    "msftauth.net",
                ]
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
            };
            if allowed {
                notices::reset(id, false);
            }
            if !allowed && url != "about:blank" {
                args.SetCancel(true)?;
                send(id, json!({"error":"Liên kết ngoài dịch vụ đã bị chặn."}));
            }
        }
        Ok(())
    }));
    web.add_NavigationStarting(&guard, &mut token)?;
    let completed = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut ok = windows::Win32::Foundation::BOOL::default();
            args.IsSuccess(&mut ok)?;
            notices::reset(id, ok.as_bool());
            if ok.as_bool() {
                send(id, json!({"ready":true}));
            } else {
                send(
                    id,
                    json!({"error":"Không tải được dịch vụ. Hãy thử Tải lại."}),
                );
            }
        }
        Ok(())
    }));
    web.add_NavigationCompleted(&completed, &mut token)?;
    web.Navigate(PCWSTR(win_fs::to_wide(HOME[id]).as_ptr()))?;
    SPACE.with(|s| s.borrow_mut().views.insert(id, (host, ctrl)));
    layout();
    Ok(())
}

unsafe fn whatsapp_permission(web: &ICoreWebView2, mode: &str) -> windows::core::Result<()> {
    if mode == "check" {
        let done = ExecuteScriptCompletedHandler::create(Box::new(|_, raw| {
            let state = serde_json::from_str::<String>(&raw).unwrap_or_default();
            send(1, json!({"waPermission":state}));
            Ok(())
        }));
        return web.ExecuteScript(windows::core::w!("location.origin === 'https://web.whatsapp.com' ? Notification.permission : 'error'"), &done);
    }
    let (permission, state) = match mode {
        "allow" => (COREWEBVIEW2_PERMISSION_STATE_ALLOW, "granted"),
        "block" => (COREWEBVIEW2_PERMISSION_STATE_DENY, "denied"),
        _ => return Ok(()),
    };
    let profile: ICoreWebView2Profile4 = web.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
    let done = webview2_com::SetPermissionStateCompletedHandler::create(Box::new(move |result| {
        send(1, json!({"waPermission": if result.is_ok() { state } else { "error" }, "changed":result.is_ok()}));
        Ok(())
    }));
    profile.SetPermissionState(COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        windows::core::w!("https://web.whatsapp.com"), permission, &done)
}

pub(super) unsafe fn command(
    hwnd: HWND,
    env: &ICoreWebView2Environment,
    message: &str,
) -> windows::core::Result<()> {
    let Ok(v) = serde_json::from_str::<Value>(message) else {
        return Ok(());
    };
    let op = v["op"].as_str().unwrap_or("");
    if op == "hide" {
        hide();
        return Ok(());
    }
    let Some(id) = v["id"]
        .as_u64()
        .map(|n| n as usize)
        .filter(|n| *n < HOME.len())
    else {
        return Ok(());
    };
    if op == "notifySettings" {
        notices::configure(hwnd, &v);
        let background = if v["background"] == true { "1" } else { "0" };
        if (config::read_ini("LinguaBackground") == "1") != (background == "1") {
            config::write_ini("LinguaBackground", background);
        }
        return Ok(());
    }
    if op == "testNotice" {
        notices::test(hwnd, id);
        return Ok(());
    }
    if op == "show" || op == "warm" {
        if op == "show" {
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let xy = |key: &str, size: i32| {
                (v[key].as_f64().unwrap_or_default().clamp(0., 1.) * size as f64).round() as i32
            };
            let bounds = RECT {
                left: xy("l", client.right),
                right: xy("r", client.right),
                top: xy("t", client.bottom),
                bottom: xy("b", client.bottom),
            };
            if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
                hide();
                return Ok(());
            }
            SPACE.with(|s| {
                let mut s = s.borrow_mut();
                s.active = Some(id);
                s.bounds = bounds;
            });
            layout();
        }
        let create = SPACE.with(|s| {
            let mut s = s.borrow_mut();
            !s.views.contains_key(&id) && s.pending.insert(id)
        });
        if create {
            // WebView2 appends sibling controllers behind the full-size shell.
            // Give each service its own clipped topmost sibling inside the client.
            let host = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                windows::core::w!("STATIC"),
                PCWSTR::null(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                hwnd,
                None,
                None,
                None,
            )?;
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |status, ctrl| {
                    SPACE.with(|s| s.borrow_mut().pending.remove(&id));
                    if status.is_err() || ctrl.is_none_or(|c| init(id, host, c).is_err()) {
                        let _ = DestroyWindow(host);
                        send(
                            id,
                            json!({"error":"Không mở được WebView2. Hãy chọn lại dịch vụ."}),
                        );
                    }
                    Ok(())
                },
            ));
            if let Err(e) = env.CreateCoreWebView2Controller(host, &handler) {
                let _ = DestroyWindow(host);
                SPACE.with(|s| s.borrow_mut().pending.remove(&id));
                send(id, json!({"error":e.to_string()}));
            }
        }
        return Ok(());
    }
    // Background polling is limited to badges. Never fetch conversation text from a hidden window.
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return Ok(());
    }
    let Some(ctrl) = SPACE.with(|s| {
        let s = s.borrow();
        s.views
            .get(&id)
            .filter(|_| s.active == Some(id))
            .map(|(_, ctrl)| ctrl.clone())
    }) else {
        send(id, json!({"error":"Dịch vụ chưa sẵn sàng."}));
        return Ok(());
    };
    let web = ctrl.CoreWebView2()?;
    if op == "waPermission" && id == 1 {
        if whatsapp_permission(&web, v["mode"].as_str().unwrap_or("")).is_err() {
            send(1, json!({"waPermission":"error"}));
        }
        return Ok(());
    }
    if op == "reload" {
        return web.Navigate(PCWSTR(win_fs::to_wide(HOME[id]).as_ptr()));
    }
    if !matches!(op, "read" | "insert") || message.len() > 200_000 {
        return Ok(());
    }
    let script = format!("({})({})", include_str!("../assets/lingua-reader.js"), v);
    let action = v["action"].clone();
    let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_, raw| {
        let mut data = serde_json::from_str::<Value>(&raw).unwrap_or_default();
        if !data.is_object() {
            data = json!({});
        }
        data["action"] = action.clone();
        send(id, data);
        Ok(())
    }));
    web.ExecuteScript(PCWSTR(win_fs::to_wide(&script).as_ptr()), &handler)
}
