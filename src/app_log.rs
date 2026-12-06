//! Bounded, local structured diagnostics. Never record document text or credentials.
use parking_lot::Mutex;
use regex::Regex;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};

static LOGGER: OnceLock<Logger> = OnceLock::new();
static SECRETS: Mutex<Vec<String>> = Mutex::new(Vec::new());
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const KEEP: usize = 5;

pub fn register_secret(value: &str) {
    if value.len() < 4 {
        return;
    }
    let mut secrets = SECRETS.lock();
    if !secrets.iter().any(|s| s == value) {
        secrets.push(value.to_owned());
    }
    if secrets.len() > 16 {
        secrets.remove(0);
    }
}
pub fn redact(text: &str) -> String {
    let mut result = text.to_owned();
    for secret in SECRETS.lock().iter() {
        result = result.replace(secret, "[REDACTED]");
    }
    static KEY: OnceLock<Regex> = OnceLock::new();
    static GH_PAT: OnceLock<Regex> = OnceLock::new();
    static QUERY: OnceLock<Regex> = OnceLock::new();
    static PATH: OnceLock<Regex> = OnceLock::new();
    result = KEY
        .get_or_init(|| Regex::new(r"AIza[A-Za-z0-9_-]{12,}").unwrap())
        .replace_all(&result, "[REDACTED]")
        .into_owned();
    result = GH_PAT
        .get_or_init(|| Regex::new(r"(?:gh[pous]|github_pat)_[A-Za-z0-9_]{20,}").unwrap())
        .replace_all(&result, "[REDACTED]")
        .into_owned();
    result = QUERY
        .get_or_init(|| {
            Regex::new(r"(?i)(?:key|api_key|access_token|token|authorization)\s*[=:]\s*[^\s&,;]+")
                .unwrap()
        })
        .replace_all(&result, "credential=[REDACTED]")
        .into_owned();
    result = PATH
        .get_or_init(|| Regex::new(r"(?i)(?:[a-z]:[\\/]|\\\\)[^\r\n]*").unwrap())
        .replace_all(&result, "[LOCAL_PATH]")
        .into_owned();
    result.chars().take(2000).collect()
}
pub fn sanitize(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| {
                    let normalized: String = key
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .flat_map(char::to_lowercase)
                        .collect();
                    let private = [
                        "apikey",
                        "key",
                        "authorization",
                        "password",
                        "secret",
                        "secrets",
                        "token",
                        "githubtoken",
                        "feedbackgithubtoken",
                        "prompt",
                        "text",
                        "content",
                        "inlinedata",
                        "data",
                        "documenttext",
                        "path",
                        "filename",
                        "companyfull",
                    ]
                    .contains(&normalized.as_str());
                    (
                        key.clone(),
                        if private {
                            json!("[REDACTED]")
                        } else {
                            sanitize(value)
                        },
                    )
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().take(100).map(sanitize).collect()),
        Value::String(text) => json!(redact(text)),
        _ => value.clone(),
    }
}
struct Logger {
    directory: PathBuf,
    lock: Mutex<()>,
    max_bytes: u64,
    keep: usize,
    healthy: AtomicBool,
}
impl Logger {
    fn new(directory: PathBuf, max_bytes: u64, keep: usize) -> Self {
        Self {
            directory,
            lock: Mutex::new(()),
            max_bytes,
            keep,
            healthy: AtomicBool::new(false),
        }
    }
    fn path(&self, index: usize) -> PathBuf {
        self.directory.join(if index == 0 {
            "app.jsonl".into()
        } else {
            format!("app.{index}.jsonl")
        })
    }
    fn write(&self, level: &str, event: &str, details: Value) -> std::io::Result<()> {
        let _guard = self.lock.lock();
        fs::create_dir_all(&self.directory)?;
        let line = serde_json::to_vec(
            &json!({"time":chrono::Utc::now().to_rfc3339(),"level":level,"event":event,"version":crate::config::APP_VERSION,"details":sanitize(&details)}),
        )?;
        if fs::metadata(self.path(0))
            .map_or(false, |m| m.len() + line.len() as u64 + 1 > self.max_bytes)
        {
            let oldest = self.path(self.keep - 1);
            if oldest.is_file() {
                fs::remove_file(oldest)?;
            }
            for index in (0..self.keep - 1).rev() {
                let source = self.path(index);
                if source.is_file() {
                    fs::rename(source, self.path(index + 1))?;
                }
            }
        }
        let mut file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.path(0))?;
        file.write_all(&line)?;
        file.write_all(b"\n")?;
        file.flush()
    }
    fn tail(&self, limit: usize) -> Vec<Value> {
        let _guard = self.lock.lock();
        let mut events = std::collections::VecDeque::new();
        for index in (0..self.keep).rev() {
            if let Ok(bytes) = fs::read(self.path(index)) {
                for line in String::from_utf8_lossy(&bytes).lines() {
                    if let Ok(value) = serde_json::from_str::<Value>(line) {
                        events.push_back(sanitize(&value));
                        if events.len() > limit {
                            events.pop_front();
                        }
                    }
                }
            }
        }
        events.into_iter().collect()
    }
}
fn logger() -> &'static Logger {
    LOGGER.get_or_init(|| {
        #[cfg(test)]
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-logs");
        #[cfg(not(test))]
        let directory = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(crate::config::base_dir)
            .join("Tentamus Lab Assistant/logs");
        Logger::new(directory, MAX_BYTES, KEEP)
    })
}
pub fn event(level: &str, event: &str, details: Value) {
    let result = logger().write(level, event, details);
    logger().healthy.store(result.is_ok(), Ordering::Release);
}
pub fn directory() -> &'static Path {
    &logger().directory
}
pub fn report(limit: usize) -> Value {
    json!({"ok":true,"version":crate::config::APP_VERSION,"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,"loggingHealthy":logger().healthy.load(Ordering::Acquire),"retentionFiles":KEEP,"maxFileBytes":MAX_BYTES,"events":logger().tail(limit.clamp(1,2000))})
}
pub fn init() {
    register_secret(&crate::config::read_ini("GeminiApiKey"));
    register_secret(&crate::config::read_ini(crate::feedback::KEY_GH_TOKEN));
    event(
        "INFO",
        "app_started",
        json!({"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH}),
    );
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        event("ERROR", "panic", json!({"error":info.to_string()}));
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logs_rotate_and_do_not_leak_credentials_paths_or_documents() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("log-{}", uuid::Uuid::new_v4()));
        let logger = Logger::new(dir.clone(), 450, 3);
        register_secret("synthetic-private-key");
        for index in 0..12 {
            logger.write("WARN", "fallback", json!({"index":index,"apiKey":"synthetic-private-key","text":"PRIVATE DOCUMENT","error":"timeout key=synthetic-private-key C:\\Customer Folder\\private.pdf"})).unwrap();
        }
        assert!(fs::read_dir(&dir).unwrap().count() <= 3);
        let events = logger.tail(100);
        assert_eq!(events.last().unwrap()["details"]["index"], 11);
        let raw = serde_json::to_string(&events).unwrap();
        for private in [
            "synthetic-private-key",
            "PRIVATE DOCUMENT",
            "Customer Folder",
            "private.pdf",
        ] {
            assert!(!raw.contains(private));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
