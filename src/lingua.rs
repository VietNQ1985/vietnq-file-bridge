use super::*;
use std::collections::{HashMap, HashSet};

const HOME: [&str; 3] = [
    "https://outlook.office.com/mail/",
    "https://web.whatsapp.com/",
    "https://teams.microsoft.com/",
];

#[derive(Default)]
struct Workspace {
    views: HashMap<usize, ICoreWebView2Controller>,
    pending: HashSet<usize>,
    active: Option<usize>,
    bounds: RECT,
}
thread_local! {static SPACE: RefCell<Workspace> = RefCell::new(Workspace::default());}

unsafe fn send(id: usize, data: Value) {
    let main = WINDOW.with(|w| w.borrow().as_ref().and_then(|s| s.webview.clone()));
    if let Some(web) = main {
        let msg = json!({"lingua":id,"data":data}).to_string();
        let _ = web.PostWebMessageAsJson(PCWSTR(win_fs::to_wide(&msg).as_ptr()));
    }
}

unsafe fn layout() {
    let (views, active, bounds) = SPACE.with(|s| {
        let s = s.borrow();
        (s.views.clone(), s.active, s.bounds)
    });
    for (key, view) in views {
        let show = Some(key) == active;
        if show {
            let _ = view.SetBounds(bounds);
            let _ = view.NotifyParentWindowPositionChanged();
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
    for view in old.views.into_values() {
        let _ = view.Close();
    }
}

unsafe fn init(id: usize, ctrl: ICoreWebView2Controller) -> windows::core::Result<()> {
    ctrl.SetIsVisible(false)?;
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
            let allowed = if id == 1 {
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
            if !ok.as_bool() {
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
    SPACE.with(|s| s.borrow_mut().views.insert(id, ctrl));
    layout();
    Ok(())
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
        let create = SPACE.with(|s| {
            let mut s = s.borrow_mut();
            s.active = Some(id);
            s.bounds = bounds;
            !s.views.contains_key(&id) && s.pending.insert(id)
        });
        layout();
        if create {
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |status, ctrl| {
                    SPACE.with(|s| s.borrow_mut().pending.remove(&id));
                    if status.is_err() || ctrl.is_none_or(|c| init(id, c).is_err()) {
                        send(
                            id,
                            json!({"error":"Không mở được WebView2. Hãy chọn lại dịch vụ."}),
                        );
                    }
                    Ok(())
                },
            ));
            if let Err(e) = env.CreateCoreWebView2Controller(hwnd, &handler) {
                SPACE.with(|s| s.borrow_mut().pending.remove(&id));
                send(id, json!({"error":e.to_string()}));
            }
        }
        return Ok(());
    }
    let Some(ctrl) = SPACE.with(|s| {
        let s = s.borrow();
        s.views.get(&id).filter(|_| s.active == Some(id)).cloned()
    }) else {
        send(id, json!({"error":"Dịch vụ chưa sẵn sàng."}));
        return Ok(());
    };
    let web = ctrl.CoreWebView2()?;
    if op == "reload" {
        return web.Navigate(PCWSTR(win_fs::to_wide(HOME[id]).as_ptr()));
    }
    if !matches!(op, "read" | "insert") || message.len() > 200_000 {
        return Ok(());
    }
    let script = format!("({})({})", include_str!("../assets/lingua-reader.js"), v);
    let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_, raw| {
        let data = serde_json::from_str::<Value>(&raw).unwrap_or_default();
        send(id, data);
        Ok(())
    }));
    web.ExecuteScript(PCWSTR(win_fs::to_wide(&script).as_ptr()), &handler)
}
