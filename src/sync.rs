use parking_lot::{Condvar, Mutex};
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

struct PendingApply {
    req_id: String,
    updates: Value,
    result: Option<Value>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

struct SyncHub {
    seq: u64,
    state: Option<Value>,
    pending: Option<PendingApply>,
}

static HUB: OnceLock<Mutex<SyncHub>> = OnceLock::new();

fn hub() -> &'static Mutex<SyncHub> {
    HUB.get_or_init(|| {
        Mutex::new(SyncHub {
            seq: 0,
            state: None,
            pending: None,
        })
    })
}

pub fn set_state(state: Value) -> u64 {
    let mut h = hub().lock();
    h.seq += 1;
    h.state = Some(state);
    h.seq
}

pub fn get_state(since: u64) -> Value {
    let h = hub().lock();
    match &h.state {
        Some(st) if h.seq != since => json!({
            "ok": true,
            "changed": true,
            "seq": h.seq,
            "state": st
        }),
        _ => json!({
            "ok": true,
            "changed": false,
            "seq": h.seq
        }),
    }
}

pub fn submit_apply(updates: Value) -> Value {
    let req_id = format!(
        "r_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let done = Arc::new((Mutex::new(false), Condvar::new()));
    {
        let mut h = hub().lock();
        h.pending = Some(PendingApply {
            req_id: req_id.clone(),
            updates,
            result: None,
            done: done.clone(),
        });
    }

    let (lock, cvar) = &*done;
    let mut finished = lock.lock();
    if !*finished {
        cvar.wait_for(&mut finished, Duration::from_secs(20));
    }

    let mut h = hub().lock();
    let res = if h.pending.as_ref().map(|p| p.req_id == req_id).unwrap_or(false) {
        h.pending.take().and_then(|p| p.result)
    } else {
        None
    };

    res.unwrap_or_else(|| {
        json!({
            "ok": false,
            "error": "Không nhận được phản hồi từ tab Arito (hãy đảm bảo tab Nhập KQ Arito đang mở và đã cài Extension)."
        })
    })
}

pub fn get_pending_apply() -> Value {
    let h = hub().lock();
    match &h.pending {
        Some(p) if p.result.is_none() => json!({
            "ok": true,
            "needsSync": h.state.is_none(),
            "hasPending": true,
            "reqId": p.req_id,
            "updates": p.updates
        }),
        _ => json!({
            "ok": true,
            "needsSync": h.state.is_none(),
            "hasPending": false
        }),
    }
}

pub fn complete_apply(req_id: &str, result: Value) {
    let done = {
        let mut h = hub().lock();
        if let Some(p) = h.pending.as_mut() {
            if p.req_id == req_id {
                p.result = Some(result);
                Some(p.done.clone())
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some(pair) = done {
        let (lock, cvar) = &*pair;
        *lock.lock() = true;
        cvar.notify_all();
    }
}

// ---------------------------------------------------------------------------
// M1A <-> DKKN Dual-Monitor Sync (Arito Screen 1 <-> Web UI Screen 2)
// ---------------------------------------------------------------------------
struct M1aHub {
    seq: u64,
    state: Option<Value>,
    cmd_seq: u64,
    pending_cmd: Option<Value>,
}

static M1A_HUB: OnceLock<Mutex<M1aHub>> = OnceLock::new();

fn m1a_hub() -> &'static Mutex<M1aHub> {
    M1A_HUB.get_or_init(|| {
        Mutex::new(M1aHub {
            seq: 0,
            state: None,
            cmd_seq: 0,
            pending_cmd: None,
        })
    })
}

pub fn m1a_set_state(state: Value) -> u64 {
    let mut h = m1a_hub().lock();
    h.seq += 1;
    h.state = Some(state);
    h.seq
}

pub fn m1a_get_state(since: u64) -> Value {
    let h = m1a_hub().lock();
    match &h.state {
        Some(st) if h.seq != since => json!({
            "ok": true,
            "changed": true,
            "seq": h.seq,
            "state": st
        }),
        _ => json!({
            "ok": true,
            "changed": false,
            "seq": h.seq
        }),
    }
}

pub fn m1a_push_command(mut cmd: Value) -> u64 {
    let mut h = m1a_hub().lock();
    h.cmd_seq += 1;
    if let Some(obj) = cmd.as_object_mut() {
        obj.insert("cmdSeq".to_string(), json!(h.cmd_seq));
    }
    h.pending_cmd = Some(cmd);
    h.cmd_seq
}

pub fn m1a_take_command() -> Value {
    let mut h = m1a_hub().lock();
    match h.pending_cmd.take() {
        Some(cmd) => json!({
            "ok": true,
            "hasCommand": true,
            "command": cmd
        }),
        None => json!({
            "ok": true,
            "hasCommand": false
        }),
    }
}
