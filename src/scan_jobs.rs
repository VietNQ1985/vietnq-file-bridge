//! Per-page jobs: generation watermarks reject late starts and late cancellations.
use crate::scan_task::Cancellation;
use parking_lot::{Condvar, Mutex};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};
pub struct Job {
    pub id: String,
    pub token: Cancellation,
    state: Mutex<State>,
    ready: Condvar,
    wait_for_batch: bool,
}
struct State {
    events: Vec<Value>,
    progress: Value,
    result: Option<Value>,
}
impl Job {
    pub fn event(&self, event: Value) {
        let mut state = self.state.lock();
        if !self.token.is_cancelled() {
            state.events.push(event);
            self.ready.notify_all();
        }
    }
    pub fn progress(&self, value: Value) {
        if !self.token.is_cancelled() {
            self.state.lock().progress = value;
        }
    }
    pub fn finish(&self, result: Value) {
        self.state.lock().result = Some(result);
        self.ready.notify_all();
    }
    #[cfg(test)]
    pub fn worker_finished(&self) -> bool {
        self.state.lock().result.is_some()
    }
    pub fn snapshot(&self, cursor: Option<usize>) -> Value {
        let mut state = self.state.lock();
        // Only opt-in Explorer reads wait. Never hold the registry lock or
        // block other readers while a share is idle. Keep cursor replayable.
        if self.wait_for_batch
            && cursor == Some(state.events.len())
            && state.result.is_none()
            && !self.token.is_cancelled()
        {
            self.ready
                .wait_for(&mut state, std::time::Duration::from_millis(120));
        }
        let start = cursor.unwrap_or(state.events.len()).min(state.events.len());
        let end = (start + 8).min(state.events.len());
        let more = end < state.events.len();
        let cancelled = self.token.is_cancelled();
        json!({"ok":true,"jobId":self.id,"done":cancelled||state.result.is_some(),"cancelled":cancelled,
            "progress":state.progress,"events":&state.events[start..end],"cursor":end,"hasMore":more,
            "result":if cancelled {Some(json!({"ok":false,"cancelled":true,"error":crate::scan_task::CANCELLED}))} else if !more {state.result.clone()} else {None}})
    }
}
#[derive(Default)]
pub struct Jobs(Mutex<Registry>);
#[derive(Default)]
struct Registry {
    jobs: HashMap<String, Arc<Job>>,
    order: VecDeque<String>,
    clients: HashMap<String, (u64, Option<String>)>,
}
impl Jobs {
    pub fn has_active(&self) -> bool {
        self.0
            .lock()
            .jobs
            .values()
            .any(|job| job.state.lock().result.is_none())
    }
    #[cfg(test)]
    pub fn get(&self, id: &str) -> Option<Arc<Job>> {
        self.0.lock().jobs.get(id).cloned()
    }
    pub fn begin(&self, body: &Value) -> Result<Arc<Job>, String> {
        self.begin_policy(body, false)
    }
    /// Explorer needs only the latest read for a page, including when an old
    /// start response was aborted before the page received its job ID.
    pub fn begin_latest(&self, body: &Value) -> Result<Arc<Job>, String> {
        self.begin_policy(body, true)
    }
    fn begin_policy(&self, body: &Value, compact: bool) -> Result<Arc<Job>, String> {
        let client = body["clientId"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let generation = body["generation"].as_u64().unwrap_or(1);
        let mut registry = self.0.lock();
        if let Some((previous, id)) = registry.clients.get(&client).cloned() {
            if generation <= previous {
                return Err("stale".into());
            }
            if let Some(job) = id.as_ref().and_then(|id| registry.jobs.get(id)) {
                job.token.cancel();
            }
            if compact {
                if let Some(old) = id {
                    registry.jobs.remove(&old);
                    registry.order.retain(|id| id != &old);
                }
            }
        }
        while registry.jobs.len() >= 64 {
            if let Some(old) = registry.order.pop_front() {
                if let Some(job) = registry.jobs.remove(&old) {
                    job.token.cancel();
                }
                for (_, id) in registry.clients.values_mut() {
                    if id.as_ref() == Some(&old) {
                        *id = None;
                    }
                }
            }
        }
        // An inactive document may be forgotten; the active jobs retain their own tokens.
        if registry.clients.len() > 512 {
            registry.clients.retain(|_, (_, id)| id.is_some());
        }
        let job = Arc::new(Job {
            id: uuid::Uuid::new_v4().to_string(),
            token: Cancellation::default(),
            ready: Condvar::new(),
            wait_for_batch: compact && body["waitForBatch"] == true,
            state: Mutex::new(State {
                events: vec![],
                progress: json!({"completed":0,"total":0,"label":"Đang đọc thư mục…"}),
                result: None,
            }),
        });
        registry
            .clients
            .insert(client, (generation, Some(job.id.clone())));
        registry.order.push_back(job.id.clone());
        registry.jobs.insert(job.id.clone(), job.clone());
        Ok(job)
    }
    pub fn status(&self, id: &str, cursor: Option<usize>) -> Value {
        let job = self.0.lock().jobs.get(id).cloned();
        job.map_or_else(
            || json!({"ok":false,"error":"Không tìm thấy lượt quét. Hãy quét lại."}),
            |j| j.snapshot(cursor),
        )
    }
    /// Acknowledge a drained Explorer listing without retaining all its items.
    pub fn release(&self, id: &str) {
        let mut registry = self.0.lock();
        if let Some(job) = registry.jobs.remove(id) {
            job.token.cancel();
        }
        registry.order.retain(|entry| entry != id);
        for (_, current) in registry.clients.values_mut() {
            if current.as_deref() == Some(id) {
                *current = None;
            }
        }
    }
    pub fn stats(&self) -> Value {
        let registry = self.0.lock();
        json!({"retained":registry.jobs.len(),"active":registry.jobs.values().filter(|job|job.state.lock().result.is_none()).count(),"clients":registry.clients.len()})
    }
    pub fn cancel_latest(&self, body: &Value) -> Value {
        let mut registry = self.0.lock();
        let id = if let Some(client) = body["clientId"].as_str() {
            let generation = body["generation"].as_u64().unwrap_or(0);
            match registry.clients.get(client).cloned() {
                Some((previous, id)) if generation >= previous => {
                    registry.clients.insert(client.into(), (generation, None));
                    id
                }
                None => {
                    registry.clients.insert(client.into(), (generation, None));
                    None
                }
                _ => None,
            }
        } else {
            body["id"].as_str().map(str::to_owned)
        };
        if let Some(id) = id {
            if let Some(job) = registry.jobs.remove(&id) {
                job.token.cancel();
            }
            registry.order.retain(|entry| entry != &id);
        }
        json!({"ok":true})
    }
    pub fn cancel(&self, body: &Value) -> Value {
        let mut registry = self.0.lock();
        if let Some(client) = body["clientId"].as_str().filter(|s| s.len() <= 128) {
            let generation = body["generation"].as_u64().unwrap_or(0);
            if let Some((previous, id)) = registry.clients.get(client) {
                if generation >= *previous {
                    if let Some(job) = id.as_ref().and_then(|id| registry.jobs.get(id)) {
                        job.token.cancel();
                    }
                    registry.clients.insert(client.into(), (generation, None));
                }
            } else {
                registry.clients.insert(client.into(), (generation, None));
            }
        } else if let Some(job) = body["id"].as_str().and_then(|id| registry.jobs.get(id)) {
            job.token.cancel();
        }
        json!({"ok":true})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_reads_discard_abandoned_results_without_losing_generation_guards() {
        let jobs = Jobs::default();
        let first = jobs
            .begin_latest(&json!({"clientId":"explorer","generation":1}))
            .unwrap();
        first.event(json!({"items":["old result"]}));
        let mut latest = first.clone();
        for generation in 2..=100 {
            latest = jobs
                .begin_latest(&json!({"clientId":"explorer","generation":generation}))
                .unwrap();
            assert_eq!(jobs.stats()["retained"], 1);
        }
        assert!(first.token.is_cancelled());
        assert!(jobs.get(&first.id).is_none());
        assert!(jobs
            .begin_latest(&json!({"clientId":"explorer","generation":99}))
            .is_err());
        jobs.cancel_latest(&json!({"clientId":"explorer","generation":99}));
        assert!(!latest.token.is_cancelled());
        jobs.cancel_latest(&json!({"clientId":"explorer","generation":100}));
        assert!(latest.token.is_cancelled());
        assert_eq!(jobs.stats()["retained"], 0);
        assert!(jobs
            .begin_latest(&json!({"clientId":"explorer","generation":100}))
            .is_err());
        let next = jobs
            .begin_latest(&json!({"clientId":"explorer","generation":101}))
            .unwrap();
        jobs.release(&next.id);
        assert_eq!(jobs.stats()["active"], 0);
    }
    #[test]
    fn generation_order_and_client_isolation() {
        let jobs = Jobs::default();
        let a = jobs.begin(&json!({"clientId":"a","generation":1})).unwrap();
        let b = jobs.begin(&json!({"clientId":"b","generation":1})).unwrap();
        let next = jobs.begin(&json!({"clientId":"a","generation":3})).unwrap();
        assert!(a.token.is_cancelled());
        assert!(!b.token.is_cancelled());
        assert!(jobs.begin(&json!({"clientId":"a","generation":2})).is_err());
        jobs.cancel(&json!({"clientId":"a","generation":1}));
        assert!(!next.token.is_cancelled());
        jobs.cancel(&json!({"clientId":"a","generation":4}));
        assert!(next.token.is_cancelled());
        assert!(jobs.begin(&json!({"clientId":"a","generation":4})).is_err());
    }
    #[test]
    fn cursor_is_replayable_and_drains_before_result() {
        let jobs = Jobs::default();
        let job = jobs.begin(&json!({})).unwrap();
        for i in 0..20 {
            job.event(json!({"index":i}));
        }
        job.finish(json!({"ok":true}));
        let first = job.snapshot(Some(0));
        assert_eq!(first, job.snapshot(Some(0)));
        assert_eq!(first["hasMore"], true);
        assert!(first["result"].is_null());
        let second = job.snapshot(Some(first["cursor"].as_u64().unwrap() as usize));
        let last = job.snapshot(Some(second["cursor"].as_u64().unwrap() as usize));
        assert_eq!(last["hasMore"], false);
        assert_eq!(last["result"]["ok"], true);
        assert_eq!(job.snapshot(None)["result"]["ok"], true);
    }
}
