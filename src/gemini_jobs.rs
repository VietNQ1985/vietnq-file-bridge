//! Per-request cancellation; an early cancel remains a tombstone for that id.
use crate::scan_task::Cancellation;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::OnceLock,
    time::{Duration, Instant},
};

struct Entry {
    token: Cancellation,
    finished: Option<Instant>,
    started: bool,
    created: Instant,
}
static JOBS: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
thread_local! {static ACTIVE: RefCell<Option<Cancellation>> = const { RefCell::new(None) };}
pub fn current_token() -> Cancellation {
    ACTIVE.with(|v| v.borrow().clone()).unwrap_or_default()
}
pub fn with_token<T>(token: &Cancellation, action: impl FnOnce() -> T) -> T {
    struct Scope(Option<Cancellation>);
    impl Drop for Scope {
        fn drop(&mut self) {
            ACTIVE.with(|v| *v.borrow_mut() = self.0.take());
        }
    }
    let old = ACTIVE.with(|v| v.replace(Some(token.clone())));
    let _scope = Scope(old);
    let _io = token.io_guard();
    action()
}
fn jobs() -> &'static Mutex<HashMap<String, Entry>> {
    JOBS.get_or_init(Default::default)
}
fn prune(map: &mut HashMap<String, Entry>) {
    map.retain(|_, v| {
        v.finished
            .map(|t| t.elapsed() < Duration::from_secs(300))
            .unwrap_or(v.started || v.created.elapsed() < Duration::from_secs(300))
    });
}
fn id(body: &Value) -> Result<String, Value> {
    body["operationId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| {
            uuid::Uuid::parse_str(s)
                .map(|u| u.to_string())
                .map_err(|_| json!({"ok":false,"error":"Mã tác vụ không hợp lệ."}))
        })
        .unwrap_or_else(|| Ok(uuid::Uuid::new_v4().to_string()))
}
pub fn cancelled() -> Value {
    json!({"ok":false,"cancelled":true,"error":"Đã dừng tác vụ."})
}
pub fn cancel(body: &Value) -> Value {
    if body["operationId"].as_str().unwrap_or("").is_empty() {
        return json!({"ok":false,"error":"Thiếu mã tác vụ cần dừng."});
    }
    let id = match id(body) {
        Ok(id) => id,
        Err(v) => return v,
    };
    let mut map = jobs().lock();
    prune(&mut map);
    if map.len() >= 128 && !map.contains_key(&id) {
        return json!({"ok":false,"error":"Có quá nhiều tác vụ đang chờ."});
    }
    let entry = map.entry(id.clone()).or_insert_with(|| Entry {
        token: Cancellation::default(),
        finished: Some(Instant::now()),
        started: false,
        created: Instant::now(),
    });
    entry.token.cancel();
    if !entry.started {
        entry.finished = Some(Instant::now());
    }
    json!({"ok":true,"cancelled":true,"operationId":id})
}
pub fn run(body: &Value, action: impl FnOnce(&Value) -> Value) -> Value {
    let id = match id(body) {
        Ok(id) => id,
        Err(v) => return v,
    };
    let token = {
        let mut map = jobs().lock();
        prune(&mut map);
        if let Some(e) = map.get_mut(&id) {
            if e.token.is_cancelled() {
                return cancelled();
            }
            if e.started || e.finished.is_some() {
                return json!({"ok":false,"error":"Mã tác vụ đã được sử dụng."});
            }
            e.started = true;
            e.token.clone()
        } else {
            if map.len() >= 128 {
                return json!({"ok":false,"error":"Có quá nhiều tác vụ đang chờ."});
            }
            if map.values().filter(|e| e.finished.is_none()).count() >= 3 {
                return json!({"ok":false,"busy":true,"error":"Đang xử lý các tác vụ Gemini khác. Dừng lượt cũ hoặc chờ hoàn tất."});
            }
            let token = Cancellation::default();
            map.insert(
                id.clone(),
                Entry {
                    token: token.clone(),
                    finished: None,
                    started: true,
                    created: Instant::now(),
                },
            );
            token
        }
    };
    struct Done(String);
    impl Drop for Done {
        fn drop(&mut self) {
            if let Some(e) = jobs().lock().get_mut(&self.0) {
                e.finished = Some(Instant::now());
            }
        }
    }
    let _done = Done(id.clone());
    let mut result = with_token(&token, || action(body));
    if token.is_cancelled() {
        result = cancelled();
    }
    result["operationId"] = json!(id);
    result
}

/// Input validation is part of the same operation, so slow network-file I/O can
/// be stopped before the OCR/analysis request has even been submitted.
pub fn preflight(body: &Value, action: impl FnOnce(&Value) -> Value) -> Value {
    if body["operationId"].as_str().unwrap_or("").is_empty() {
        return action(body);
    }
    let id = match id(body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let token = {
        let mut map = jobs().lock();
        prune(&mut map);
        if let Some(e) = map.get(&id) {
            if e.token.is_cancelled() {
                return cancelled();
            }
            if e.started || e.finished.is_some() {
                return json!({"ok":false,"error":"Mã tác vụ đã được sử dụng."});
            }
            e.token.clone()
        } else {
            if map.len() >= 128 || map.values().filter(|e| e.finished.is_none()).count() >= 3 {
                return json!({"ok":false,"busy":true,"error":"Đang xử lý các tác vụ Gemini khác."});
            }
            let token = Cancellation::default();
            map.insert(
                id.clone(),
                Entry {
                    token: token.clone(),
                    started: false,
                    created: Instant::now(),
                    finished: None,
                },
            );
            token
        }
    };
    struct Finish {
        id: String,
        keep: bool,
    }
    impl Drop for Finish {
        fn drop(&mut self) {
            if !self.keep {
                if let Some(e) = jobs().lock().get_mut(&self.id) {
                    e.finished = Some(Instant::now());
                }
            }
        }
    }
    let mut finish = Finish { id, keep: false };
    let result = with_token(&token, || action(body));
    if token.is_cancelled() {
        return cancelled();
    }
    finish.keep = result["ok"] == true;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preflight_and_analysis_share_cancellation_but_not_future_operations() {
        let body = json!({"operationId":uuid::Uuid::new_v4().to_string()});
        assert_eq!(preflight(&body, |_| json!({"ok":true}))["ok"], true);
        cancel(&body);
        assert_eq!(
            run(&body, |_| panic!("cancelled validation must not proceed"))["cancelled"],
            true
        );
        let fresh = json!({"operationId":uuid::Uuid::new_v4().to_string()});
        assert_eq!(preflight(&fresh, |_| json!({"ok":true}))["ok"], true);
        assert_eq!(
            run(&fresh, |_| json!({"ok":!current_token().is_cancelled()}))["ok"],
            true
        );
    }
    #[test]
    fn cancel_before_start_never_runs_and_other_ids_still_work() {
        let body = json!({"operationId":uuid::Uuid::new_v4().to_string()});
        assert_eq!(cancel(&body)["ok"], true);
        assert_eq!(
            run(&body, |_| panic!("early cancellation was ignored"))["cancelled"],
            true
        );
        assert_eq!(run(&json!({}), |_| json!({"ok":true}))["ok"], true);
    }
    #[test]
    fn cancellation_reaches_worker_scope_discards_late_results_and_cleans_up() {
        let body = json!({"operationId":uuid::Uuid::new_v4().to_string()});
        let next = body.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            run(&next, |_| {
                let token = current_token();
                let child = token.clone();
                let nested = std::thread::spawn(move || {
                    with_token(&child, || {
                        tx.send(()).unwrap();
                        while !current_token().is_cancelled() {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    })
                });
                nested.join().unwrap();
                json!({"ok":true,"text":"late result must not be used"})
            })
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(run(&body, |_| panic!("duplicate execution"))["ok"], false);
        cancel(&body);
        assert_eq!(worker.join().unwrap()["cancelled"], true);
        assert!(!current_token().is_cancelled());
    }
}
