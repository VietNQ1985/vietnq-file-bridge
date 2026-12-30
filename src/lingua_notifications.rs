// Service order matches HOME. Only numeric totals go back to the local viewer.
use super::*;
use std::time::{Duration, Instant};
use windows::{
    core::{IInspectable, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
    UI::Notifications::{ToastNotification, ToastNotificationManager},
};
pub(super) const TIMER: usize = 0x4c48;
pub(super) const ACTIVATE: u32 = WM_APP + 84;
const NAMES: [&str; 4] = ["Outlook", "WhatsApp", "Microsoft Teams", "Zalo Web"];
#[derive(Default)]
struct Watch {
    count: Option<u32>,
    ready: Option<Instant>,
    in_flight: Option<Instant>,
    last_notice: Option<Instant>,
    toast: Option<ToastNotification>,
}
#[derive(Default)]
struct Alerts {
    services: [Watch; 4],
    enabled: u8,
    sound: bool,
    preview: bool,
}
thread_local! {static ALERTS:RefCell<Alerts>=RefCell::new(Alerts::default());}

pub(super) fn reset(id: usize, loaded: bool) {
    ALERTS.with(|s| {
        let mut s = s.borrow_mut();
        let w = &mut s.services[id];
        w.count = None;
        w.ready = loaded.then(Instant::now);
        w.in_flight = None;
    });
}
pub(super) unsafe fn configure(hwnd: HWND, v: &Value) {
    let enabled = (v["enabled"].as_u64().unwrap_or_default() & 15) as u8;
    ALERTS.with(|s| {
        let mut s = s.borrow_mut();
        s.enabled = enabled;
        s.sound = v["sound"] == true;
        s.preview = v["preview"] == true;
    });
    let _ = SetTimer(hwnd, TIMER, 4000, None);
    publish();
}
unsafe fn publish() {
    let counts = ALERTS.with(|s| {
        s.borrow()
            .services
            .each_ref()
            .map(|w| w.count.unwrap_or_default())
    });
    send(0, json!({"counts":counts}));
}
pub(super) unsafe fn poll(hwnd: HWND) {
    let views = SPACE.with(|s| s.borrow().views.clone());
    for (id, (_, ctrl)) in views {
        let Some((token, preview)) = ALERTS.with(|s| {
            let mut s = s.borrow_mut();
            let preview = s.preview && s.enabled & (1 << id) != 0;
            let w = &mut s.services[id];
            if w.ready.is_none()
                || w.in_flight
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(15))
            {
                return None;
            }
            let token = Instant::now();
            w.in_flight = Some(token);
            Some((token, preview))
        }) else {
            continue;
        };
        let Ok(web) = ctrl.CoreWebView2() else {
            continue;
        };
        let script = format!(
            "({})({id},{preview})",
            include_str!("../assets/lingua-unread.js")
        );
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_, raw| {
            let data: Value = serde_json::from_str(&raw).unwrap_or_default();
            let Some(count) = data["count"].as_u64().filter(|c| *c <= 999999) else {
                ALERTS.with(|s| {
                    let mut s = s.borrow_mut();
                    let w = &mut s.services[id];
                    if w.in_flight == Some(token) {
                        w.in_flight = None;
                    }
                });
                return Ok(());
            };
            let count = count as u32;
            let (changed, notify, sound, preview) = ALERTS.with(|s| {
                let mut s = s.borrow_mut();
                let enabled = s.enabled & (1 << id) != 0;
                let w = &mut s.services[id];
                if w.in_flight != Some(token) {
                    return (false, false, false, false);
                }
                w.in_flight = None;
                let prev = w.count.replace(count);
                let notify = enabled
                    && prev.is_some_and(|n| count > n)
                    && w.ready
                        .is_some_and(|t| t.elapsed() >= Duration::from_secs(10))
                    && w.last_notice
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(6));
                if notify {
                    w.last_notice = Some(Instant::now())
                }
                (prev != Some(count), notify, s.sound, s.preview)
            });
            if changed {
                publish()
            }
            if notify {
                let detail = if preview {
                    data["snippet"].as_str().unwrap_or_default()
                } else {
                    ""
                };
                if toast(hwnd, id, count, sound, detail).is_err() {
                    send(id, json!({"noticeError":true}));
                }
            }
            Ok(())
        }));
        let _ = web.ExecuteScript(PCWSTR(win_fs::to_wide(&script).as_ptr()), &handler);
    }
}

pub(super) unsafe fn test(hwnd: HWND, id: usize) {
    let sound = ALERTS.with(|s| s.borrow().sound);
    let ok = toast(hwnd, id, 0, sound, "").is_ok();
    send(id, json!({"testNotice":ok}));
}

unsafe fn toast(
    hwnd: HWND,
    id: usize,
    count: u32,
    sound: bool,
    snippet: &str,
) -> windows::core::Result<()> {
    let name = win_fs::to_wide("Tentamus Lab Assistant");
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        windows::core::w!("Software\\Classes\\AppUserModelId\\Tentamus.LabAssistant"),
        windows::core::w!("DisplayName"),
        REG_SZ.0,
        Some(name.as_ptr().cast()),
        (name.len() * 2) as u32,
    )
    .ok()?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
        "Tentamus.LabAssistant",
    ))?;
    let title = NAMES[id];
    let body = if count == 0 {
        "Thông báo thử • Nhấn để mở Lingua".to_owned()
    } else if snippet.is_empty() {
        format!(
            "Bạn có {count} {} chưa đọc.",
            if id == 0 { "email" } else { "tin nhắn" }
        )
    } else {
        snippet
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect::<String>()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let audio = if sound {
        ""
    } else {
        "<audio silent=\"true\"/>"
    };
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(format!("<toast><visual><binding template=\"ToastGeneric\"><text>{title} · Lingua</text><text>{body}</text></binding></visual>{audio}</toast>")))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(format!("lingua{id}")))?;
    let target = hwnd.0 as isize;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, _| {
            let _ = PostMessageW(HWND(target as *mut _), ACTIVATE, WPARAM(id), LPARAM(0));
            Ok(())
        },
    ))?;
    notifier.Show(&toast)?;
    ALERTS.with(|s| s.borrow_mut().services[id].toast = Some(toast));
    Ok(())
}
