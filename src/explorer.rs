//! Non-recursive file browser. Enumeration never opens files, resolves shortcuts,
//! or requests thumbnails; Windows Shell owns copy/move/recycle operations.
use crate::{rustyfiles, scan_jobs::Jobs, win_fs};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HANDLE, HGLOBAL, HWND},
        Storage::FileSystem::{GetLogicalDrives, MoveFileExW, MOVE_FILE_FLAGS},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        },
        UI::Shell::{
            DragQueryFileW, FileOperation, IFileOperation, IFileOperationProgressSink, IShellItem,
            SHCreateItemFromParsingName, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE,
            FOF_NOCONFIRMMKDIR, FOF_RENAMEONCOLLISION, FOF_WANTNUKEWARNING, HDROP,
        },
    },
};

static READS: OnceLock<Jobs> = OnceLock::new();
static OPS: OnceLock<Jobs> = OnceLock::new();
static COUNTS: OnceLock<Jobs> = OnceLock::new();
type CountCache = std::collections::HashMap<(String, bool), (Instant, u64)>;
static COUNT_CACHE: OnceLock<Mutex<CountCache>> = OnceLock::new();
static OP_LOCK: Mutex<()> = Mutex::new(());
static UNDO: Mutex<Option<Undo>> = Mutex::new(None);
static CLIPBOARD: Mutex<()> = Mutex::new(());
static PREFERENCES_LOCK: Mutex<()> = Mutex::new(());
fn preferences_under(root: &Path, local: bool) -> PathBuf {
    root.join("Tentamus Lab Assistant")
        .join("ui")
        .join(if local {
            "explorer-local.json"
        } else {
            "explorer.json"
        })
}
fn preferences_path() -> Result<PathBuf, String> {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData/Local")))
        .ok_or("Không tìm được thư mục cấu hình của tài khoản Windows.")?;
    Ok(preferences_under(&root, crate::config::LOCAL_PREVIEW))
}
fn normalize_preferences(body: &Value) -> Result<Value, String> {
    if !body.is_object() {
        return Err("Cấu hình Explorer không hợp lệ.".into());
    }
    let path = body["path"].as_str().unwrap_or("");
    if !path.is_empty() {
        checked_path(path)?;
    }
    let mut widths = serde_json::Map::new();
    for name in ["link", "name", "modifiedMs", "count", "size"] {
        if let Some(width) = body["columnWidths"][name]
            .as_u64()
            .filter(|v| (36..=1800).contains(v))
        {
            widths.insert(name.into(), json!(width));
        }
    }
    let mut prefs = json!({"path":path,"preview":body["preview"].as_bool().unwrap_or(true),"previewWidth":body["previewWidth"].as_u64().unwrap_or(310).clamp(220,1000),"view":if body["view"]=="icons"{"icons"}else{"details"},"showHidden":body["showHidden"].as_bool().unwrap_or(false),"counts":body["counts"].as_bool().unwrap_or(true),"columnWidths":widths});
    if let Some(cols) = body["fileTableWidths"].as_array() {
        if cols.len() == 7 && cols.iter().all(|v| v.as_u64().is_some_and(|n| (30..=1800).contains(&n))) {
            prefs["fileTableWidths"] = json!(cols);
        }
    }
    Ok(prefs)
}
fn read_preferences_at(path: &Path, legacy: &str) -> Value {
    if let Ok(bytes) = std::fs::read(path) {
        if bytes.len() <= 131072 {
            if let Ok(raw) = serde_json::from_slice(&bytes) {
                if let Ok(value) = normalize_preferences(&raw) {
                    return value;
                }
            }
        }
    }
    let raw: Value = serde_json::from_str(legacy).unwrap_or(json!({}));
    let value =
        normalize_preferences(&raw).unwrap_or_else(|_| normalize_preferences(&json!({})).unwrap());
    if !path.exists() {
        let _ = crate::storage::atomic_write(path, value.to_string().as_bytes());
    }
    value
}
pub fn user_preferences() -> Value {
    let _lock = PREFERENCES_LOCK.lock();
    let legacy = crate::config::read_ini("ExplorerPreferences");
    preferences_path()
        .map(|path| read_preferences_at(&path, &legacy))
        .unwrap_or_else(|_| {
            normalize_preferences(&serde_json::from_str(&legacy).unwrap_or(json!({})))
                .unwrap_or(json!({}))
        })
}
fn merge_preferences(current: &Value, patch: &Value) -> Result<Value, String> {
    let mut current = current.clone();
    let patch = patch.as_object().ok_or("Cấu hình Explorer không hợp lệ.")?;
    for (key, value) in patch {
        if [
            "path",
            "preview",
            "previewWidth",
            "view",
            "showHidden",
            "counts",
            "columnWidths",
            "fileTableWidths",
        ]
        .contains(&key.as_str())
        {
            current[key] = value.clone();
        }
    }
    normalize_preferences(&current)
}
static READ_POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
static TREE_POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
static COUNT_POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
fn pool(
    slot: &'static OnceLock<rayon::ThreadPool>,
    threads: usize,
    label: &'static str,
) -> &'static rayon::ThreadPool {
    slot.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(move |i| format!("explorer-{label}-{i}"))
            .build()
            .expect("Explorer workers")
    })
}
pub fn health() -> Value {
    json!({"ok":true,"listing":reads().stats(),"treeSharesListingRegistry":true,"counts":counts().stats(),"operations":ops().stats(),"maxListingWorkers":3,"maxTreeWorkers":1,"maxCountWorkers":1})
}
fn reads() -> &'static Jobs {
    READS.get_or_init(Jobs::default)
}
fn ops() -> &'static Jobs {
    OPS.get_or_init(Jobs::default)
}
pub fn has_active() -> bool {
    reads().has_active() || ops().has_active() || counts().has_active()
}
fn counts() -> &'static Jobs {
    COUNTS.get_or_init(Jobs::default)
}
fn checked_path(text: &str) -> Result<PathBuf, String> {
    let text = text.trim().trim_matches('"').replace('/', "\\");
    let lower = text.to_ascii_lowercase();
    if text.is_empty()
        || text.contains('\0')
        || text.contains(['*', '?'])
        || lower.starts_with(r"\\.\")
        || lower.starts_with(r"\\?\")
    {
        return Err("Đường dẫn không hợp lệ. Dùng ổ đĩa hoặc đường dẫn mạng Windows.".into());
    }
    let path = PathBuf::from(&text);
    if !path.is_absolute() || text.chars().skip(2).any(|c| c == ':') {
        return Err("Cần đường dẫn đầy đủ, ví dụ C:\\Lab hoặc \\\\server\\share.".into());
    }
    std::path::absolute(path).map_err(|e| e.to_string())
}
fn valid_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.encode_utf16().count() <= 255
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}
pub fn roots() -> Value {
    let mut roots = vec![];
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    for (label, folder) in [
        ("Desktop", "Desktop"),
        ("Downloads", "Downloads"),
        ("Documents", "Documents"),
    ] {
        if !home.is_empty() {
            roots.push(json!({"name":label,"path":Path::new(&home).join(folder),"group":"quick"}));
        }
    }
    let template = crate::config::get_template_folder();
    if let Ok(path) = checked_path(&template) {
        let root = path.parent().and_then(Path::parent).unwrap_or(&path);
        roots.insert(0, json!({"name":"Thư mục mẫu","path":root,"group":"quick"}));
    }
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26 {
        if mask & (1 << i) != 0 {
            let path = format!("{}:\\", (b'A' + i) as char);
            roots.push(
                json!({"name":format!("Ổ {}:",(b'A'+i) as char),"path":path,"group":"drive"}),
            );
        }
    }
    let preferences = user_preferences();
    json!({"ok":true,"roots":roots,"preferences":preferences,"preferencesScope":"windows-user","home":if home.is_empty(){"C:\\".to_owned()}else{home}})
}
pub fn preferences(body: &Value) -> Value {
    let result = (|| -> Result<(), String> {
        let _lock = PREFERENCES_LOCK.lock();
        let path = preferences_path()?;
        let current = read_preferences_at(&path, &crate::config::read_ini("ExplorerPreferences"));
        let value = merge_preferences(&current, body)?;
        crate::storage::atomic_write(&path, value.to_string().as_bytes())
    })();
    match result {
        Ok(_) => json!({"ok":true,"scope":"windows-user"}),
        Err(error) => json!({"ok":false,"error":error}),
    }
}

// Ordinary folders account for nearly every row in a yearly sample directory.
// A tuple omits their common parent and flags. Links and files keep all fields.
fn listing_entry(path: &Path, e: rustyfiles::Entry, compact: bool) -> Value {
    let reparse = e.attrs & rustyfiles::attrs::REPARSE_POINT != 0;
    if compact && e.is_dir() && !reparse && !e.link {
        return json!([e.name, e.created_ms, e.modified_ms]);
    }
    json!({"name":e.name,"path":path.join(&e.name),"isDir":e.is_dir(),"size":e.size,
        "createdMs":e.created_ms,"modifiedMs":e.modified_ms,"isLink":e.link,"reparse":reparse})
}

fn valid_sample_code(code: &str) -> bool {
    code.len() == 9
        && code.bytes().enumerate().all(|(i, b)| {
            if i == 2 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

pub fn start(body: Value) -> Value {
    let path = match checked_path(body["path"].as_str().unwrap_or("")) {
        Ok(p) => p,
        Err(e) => return json!({"ok":false,"error":e}),
    };
    let lookup = match body.get("sampleCode") {
        None => None,
        Some(v) => match v.as_str() {
            Some(code) if valid_sample_code(code) => Some(code.to_owned()),
            _ => return json!({"ok":false,"error":"Mã mẫu không hợp lệ"}),
        },
    };
    let compact = body["compactFolders"] == true;
    let mut response = if compact {
        json!({"ok":true,"folderBase":path})
    } else {
        json!({"ok":true})
    };
    let job = match reads().begin_latest(&body) {
        Ok(j) => j,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    // Compact sample rows use fewer HTTP pages. The engine still emits
    // the first 32 items immediately, even with a larger follow-up batch.
    let batch_size = if compact && body["waitForBatch"] == true {
        1024
    } else {
        256
    };
    let initial = (body["waitForBatch"] == true).then(|| job.clone());
    let id = job.id.clone();
    let hidden = body["showHidden"].as_bool().unwrap_or(false);
    let workers = if body["purpose"] == "tree" {
        pool(&TREE_POOL, 1, "tree")
    } else {
        pool(&READ_POOL, 3, "list")
    };
    workers.spawn(move || {
        if job.token.is_cancelled(){job.finish(json!({"ok":false,"cancelled":true}));return;}
        let began = Instant::now();
        let mut count = 0usize;
        let mut first = None;
        let _io = job.token.io_guard();
        if let Some(code) = lookup {
            // The full enumeration remains authoritative on a miss or transient error.
            let item = rustyfiles::listing::stat_entry(&path, &code)
                .ok().flatten()
                .filter(|e| e.name == code && e.is_dir() && (hidden || e.attrs & 6 == 0))
                .map(|e| listing_entry(&path, e, false));
            job.finish(json!({"ok":true,"item":item}));
            return;
        }
        let result = rustyfiles::listing::list_explorer_dir(
            &path,
            batch_size,
            &|| job.token.is_cancelled(),
            &mut |batch| {
                let items: Vec<_> = batch.into_iter()
                    .filter(|e| hidden || e.attrs & 6 == 0)
                    .map(|e| listing_entry(&path, e, compact))
                    .collect();
                if !items.is_empty() {
                    count += items.len();
                    first.get_or_insert_with(|| began.elapsed().as_secs_f64() * 1000.0);
                    let mut event = json!({});
                    event["items"] = Value::Array(items);
                    job.event(event);
                }
            },
        );
        job.finish(match result {
            Ok(_)=>json!({"ok":true,"path":path,"parent":path.parent(),"count":count,"elapsedMs":began.elapsed().as_secs_f64()*1000.0,"firstBatchMs":first}),
            Err(e)=>json!({"ok":false,"cancelled":job.token.is_cancelled(),"error":format!("Không đọc được thư mục: {e}")})
        });
    });
    if let Some(job) = initial {
        let page = job.snapshot(Some(0));
        if page["done"] == true && page["hasMore"] == false {
            reads().release(&id);
            response["released"] = Value::Bool(true);
        }
        response["initial"] = page;
    }
    response["jobId"] = Value::String(id);
    response
}
pub fn status(id: &str, cursor: Option<usize>, operation: bool, count: bool) -> Value {
    if count {
        counts().status(id, cursor)
    } else if operation {
        ops().status(id, cursor)
    } else {
        reads().status(id, cursor)
    }
}
pub fn cancel(body: &Value) -> Value {
    if body["counts"] == true {
        counts().cancel_latest(body)
    } else {
        reads().cancel_latest(body)
    }
}
pub fn release(body: &Value) -> Value {
    let id = body["id"].as_str().unwrap_or("");
    if body["counts"] == true {
        counts().release(id);
    } else if body["operation"] == true {
        ops().release(id);
    } else {
        reads().release(id);
    }
    json!({"ok":true})
}

fn direct_count(
    path: &Path,
    hidden: bool,
    token: &crate::scan_task::Cancellation,
) -> Result<u64, String> {
    let began = Instant::now();
    let mut count = 0u64;
    let _io = token.io_guard();
    rustyfiles::listing::list_dir(
        path,
        256,
        &|| token.is_cancelled() || began.elapsed().as_secs() >= 3,
        &mut |batch| {
            count += batch
                .iter()
                .filter(|e| !e.is_dir() && (hidden || e.attrs & 6 == 0))
                .count() as u64;
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(count)
}
/// Only the visible subfolders are counted, one at a time, without recursion.
pub fn start_counts(body: Value) -> Value {
    let Some(values) = body["paths"].as_array().filter(|p| p.len() <= 64) else {
        return json!({"ok":false,"error":"Chỉ đếm tối đa 64 thư mục đang hiển thị."});
    };
    let paths: Result<Vec<_>, _> = values
        .iter()
        .map(|p| checked_path(p.as_str().unwrap_or("")))
        .collect();
    let paths = match paths {
        Ok(p) => p,
        Err(e) => return json!({"ok":false,"error":e}),
    };
    let job = match counts().begin_latest(&body) {
        Ok(j) => j,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    let id = job.id.clone();
    let hidden = body["showHidden"].as_bool().unwrap_or(false);
    let refresh = body["refresh"].as_bool().unwrap_or(false);
    pool(&COUNT_POOL, 1, "count").spawn(move || {
        let cache = COUNT_CACHE.get_or_init(Default::default);
        for path in paths {
            if job.token.is_cancelled() {
                break;
            }
            let key = (path.to_string_lossy().to_lowercase(), hidden);
            let cached = if refresh {
                None
            } else {
                cache
                    .lock()
                    .get(&key)
                    .filter(|(at, _)| at.elapsed().as_secs() < 45)
                    .map(|(_, n)| *n)
            };
            let result = cached
                .map(Ok)
                .unwrap_or_else(|| direct_count(&path, hidden, &job.token));
            let event = match result {
                Ok(count) => {
                    if cached.is_none() {
                        let mut store = cache.lock();
                        if store.len() >= 2048 {
                            store.clear();
                        }
                        store.insert(key, (Instant::now(), count));
                    }
                    json!({"path":path,"count":count})
                }
                Err(error) => json!({"path":path,"error":error}),
            };
            job.event(json!({"counts":[event]}));
        }
        job.finish(json!({"ok":true}));
    });
    json!({"ok":true,"jobId":id})
}

struct Apartment;
impl Apartment {
    fn new() -> Result<Self, String> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|e| e.to_string())?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
enum Undo {
    Rename { from: PathBuf, to: PathBuf },
    NewFolder(PathBuf),
}
fn sources(body: &Value) -> Result<Vec<PathBuf>, String> {
    let values = body["paths"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 5000)
        .ok_or("Chọn từ 1 đến 5.000 mục.")?;
    let mut paths = vec![];
    for value in values {
        let p = checked_path(value.as_str().unwrap_or(""))?;
        if p.parent().is_none() {
            return Err("Không thao tác trên gốc ổ đĩa hoặc gốc chia sẻ.".into());
        }
        if !paths.iter().any(|other: &PathBuf| {
            other
                .to_string_lossy()
                .eq_ignore_ascii_case(&p.to_string_lossy())
        }) {
            paths.push(p);
        }
    }
    let all = paths.clone();
    paths.retain(|p| {
        !all.iter().any(|parent| {
            p != parent
                && p.to_string_lossy().to_lowercase().starts_with(
                    &(parent
                        .to_string_lossy()
                        .trim_end_matches('\\')
                        .to_lowercase()
                        + "\\"),
                )
        })
    });
    Ok(paths)
}
fn operate(body: &Value) -> Result<Value, String> {
    let _lock = OP_LOCK
        .try_lock()
        .ok_or("Đang có thao tác file. Chờ hoàn tất rồi thử lại.")?;
    let action = body["action"].as_str().unwrap_or("");
    if action == "undo" {
        let previous = UNDO
            .lock()
            .take()
            .ok_or("Chưa có thao tác đổi tên hoặc tạo thư mục để hoàn tác.")?;
        let result = match &previous {
            Undo::Rename { from, to } => unsafe {
                MoveFileExW(
                    PCWSTR(win_fs::to_wide(&from.to_string_lossy()).as_ptr()),
                    PCWSTR(win_fs::to_wide(&to.to_string_lossy()).as_ptr()),
                    MOVE_FILE_FLAGS(0),
                )
            }
            .map_err(|e| e.to_string()),
            Undo::NewFolder(path) => std::fs::remove_dir(path).map_err(|e| e.to_string()),
        };
        if let Err(e) = result {
            *UNDO.lock() = Some(previous);
            return Err(format!("Chưa thể hoàn tác: {e}"));
        }
        return Ok(json!({"ok":true,"count":1,"undoable":false}));
    }
    let destination = if matches!(action, "copy" | "move" | "new") {
        Some(checked_path(body["destination"].as_str().unwrap_or(""))?)
    } else {
        None
    };
    if action == "new" {
        let name = body["name"].as_str().unwrap_or("");
        if !valid_name(name) {
            return Err("Tên thư mục chưa hợp lệ trên Windows.".into());
        }
        let path = destination.unwrap().join(name);
        std::fs::create_dir(&path).map_err(|e| e.to_string())?;
        *UNDO.lock() = Some(Undo::NewFolder(path));
        return Ok(json!({"ok":true,"count":1,"undoable":true}));
    }
    if !matches!(action, "copy" | "move" | "rename" | "trash") {
        return Err("Thao tác không hợp lệ.".into());
    }
    let paths = sources(body)?;
    if action == "rename" {
        if paths.len() != 1 {
            return Err("Chọn một mục để đổi tên.".into());
        }
        let name = body["name"].as_str().unwrap_or("");
        if !valid_name(name) {
            return Err("Tên file chưa hợp lệ trên Windows.".into());
        }
        let source = &paths[0];
        let target = source.parent().unwrap().join(name);
        unsafe {
            MoveFileExW(
                PCWSTR(win_fs::to_wide(&source.to_string_lossy()).as_ptr()),
                PCWSTR(win_fs::to_wide(&target.to_string_lossy()).as_ptr()),
                MOVE_FILE_FLAGS(0),
            )
        }
        .map_err(|e| e.to_string())?;
        *UNDO.lock() = Some(Undo::Rename {
            from: target,
            to: source.clone(),
        });
        return Ok(json!({"ok":true,"count":1,"undoable":true}));
    }
    if let Some(dest) = &destination {
        let dest = std::fs::canonicalize(dest).map_err(|e| e.to_string())?;
        for source in &paths {
            let actual = std::fs::canonicalize(source).map_err(|e| e.to_string())?;
            if dest == actual || dest.starts_with(&actual) {
                return Err("Không thể dán thư mục vào chính nó hoặc thư mục con.".into());
            }
            if action == "move" && actual.parent() == Some(dest.as_path()) {
                return Err("Mục đã nằm trong thư mục đích.".into());
            }
        }
    }
    if action == "trash" {
        if body["confirmed"] != true {
            return Err("Cần xác nhận chuyển vào Thùng rác.".into());
        }
        for p in &paths {
            let text = p.to_string_lossy();
            let drive = text.get(..3).unwrap_or("");
            if !text.as_bytes().get(1).is_some_and(|c| *c == b':')
                || unsafe {
                    windows::Win32::Storage::FileSystem::GetDriveTypeW(PCWSTR(
                        win_fs::to_wide(drive).as_ptr(),
                    ))
                } != 3
            {
                return Err("Ổ mạng/ổ tháo rời không bảo đảm có Thùng rác. Dùng Windows Explorer để xử lý mục này.".into());
            }
        }
    }
    let _apartment = Apartment::new()?;
    unsafe {
        let operation: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
        let mut flags = FOFX_ADDUNDORECORD | FOF_NOCONFIRMMKDIR | FOF_WANTNUKEWARNING;
        if action == "copy" {
            flags |= FOF_RENAMEONCOLLISION;
        }
        if action == "trash" {
            flags |= FOFX_RECYCLEONDELETE;
        }
        operation
            .SetOperationFlags(flags)
            .map_err(|e| e.to_string())?;
        let dest: Option<IShellItem> = destination
            .as_ref()
            .map(|p| {
                SHCreateItemFromParsingName(
                    PCWSTR(win_fs::to_wide(&p.to_string_lossy()).as_ptr()),
                    None,
                )
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        for path in &paths {
            let item: IShellItem = SHCreateItemFromParsingName(
                PCWSTR(win_fs::to_wide(&path.to_string_lossy()).as_ptr()),
                None,
            )
            .map_err(|e| e.to_string())?;
            match action {
                "copy" => operation.CopyItem(
                    &item,
                    dest.as_ref().unwrap(),
                    PCWSTR::null(),
                    None::<&IFileOperationProgressSink>,
                ),
                "move" => operation.MoveItem(
                    &item,
                    dest.as_ref().unwrap(),
                    PCWSTR::null(),
                    None::<&IFileOperationProgressSink>,
                ),
                _ => operation.DeleteItem(&item, None::<&IFileOperationProgressSink>),
            }
            .map_err(|e| e.to_string())?;
        }
        *UNDO.lock() = None;
        operation.PerformOperations().map_err(|e| e.to_string())?;
        if operation
            .GetAnyOperationsAborted()
            .map_err(|e| e.to_string())?
            .as_bool()
        {
            return Err(
                "Windows đã huỷ hoặc bỏ qua một phần thao tác. Danh sách sẽ được tải lại.".into(),
            );
        }
    }
    Ok(json!({"ok":true,"count":paths.len(),"undoable":false}))
}
pub fn operation(body: Value) -> Value {
    let job = match ops().begin(&body) {
        Ok(j) => j,
        Err(_) => return json!({"ok":true,"stale":true}),
    };
    let id = job.id.clone();
    std::thread::spawn(move || {
        let began = Instant::now();
        let result = operate(&body);
        job.finish(match result {
            Ok(mut value) => {
                COUNT_CACHE.get_or_init(Default::default).lock().clear();
                value["elapsedMs"] = json!(began.elapsed().as_secs_f64() * 1000.0);
                value
            }
            Err(e) => json!({"ok":false,"error":e}),
        });
    });
    json!({"ok":true,"jobId":id})
}
struct ClipboardGuard(HWND);
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0);
        }
    }
}
unsafe fn clipboard_open() -> Result<ClipboardGuard, String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
    };
    let owner = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        windows::core::w!("STATIC"),
        PCWSTR::null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        None,
        None,
        None,
        None,
    )
    .map_err(|e| e.to_string())?;
    for _ in 0..5 {
        if OpenClipboard(owner).is_ok() {
            return Ok(ClipboardGuard(owner));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = DestroyWindow(owner);
    Err("Clipboard đang bận. Thử lại sau.".into())
}
unsafe fn clipboard_data(format: u32, bytes: &[u8]) -> Result<(), String> {
    let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.to_string())?;
    let ptr = GlobalLock(memory);
    if ptr.is_null() {
        let _ = windows::Win32::Foundation::GlobalFree(memory);
        return Err("Không cấp được clipboard.".into());
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
    let _ = GlobalUnlock(memory);
    if let Err(e) = SetClipboardData(format, HANDLE(memory.0)) {
        let _ = windows::Win32::Foundation::GlobalFree(memory);
        return Err(e.to_string());
    }
    Ok(())
}
pub fn clipboard(body: Option<&Value>) -> Value {
    let result = (|| -> Result<Value, String> {
        let _lock = CLIPBOARD.lock();
        unsafe {
            if let Some(expected) = body.and_then(|b| b["clearIfPaths"].as_array()) {
                let _guard = clipboard_open()?;
                let mut matches = false;
                if let Ok(data) = GetClipboardData(15) {
                    let drop = HDROP(data.0);
                    let count = DragQueryFileW(drop, u32::MAX, None);
                    matches = count as usize == expected.len();
                    if matches {
                        for i in 0..count {
                            let len = DragQueryFileW(drop, i, None);
                            let mut buf = vec![0u16; len as usize + 1];
                            DragQueryFileW(drop, i, Some(&mut buf));
                            if Some(win_fs::from_wide_slice(&buf).as_str())
                                != expected[i as usize].as_str()
                            {
                                matches = false;
                                break;
                            }
                        }
                    }
                }
                if matches {
                    EmptyClipboard().map_err(|e| e.to_string())?;
                }
                Ok(json!({"ok":true,"cleared":matches}))
            } else if let Some(body) = body {
                let paths = sources(body)?;
                let mut bytes = vec![0u8; 20];
                bytes[0] = 20;
                bytes[16] = 1;
                for path in &paths {
                    for code in win_fs::to_wide(&path.to_string_lossy()) {
                        bytes.extend_from_slice(&code.to_le_bytes());
                    }
                }
                bytes.extend_from_slice(&[0, 0]);
                let _guard = clipboard_open()?;
                EmptyClipboard().map_err(|e| e.to_string())?;
                clipboard_data(15, &bytes)?;
                let format = RegisterClipboardFormatW(PCWSTR(
                    win_fs::to_wide("Preferred DropEffect").as_ptr(),
                ));
                let effect: u32 = if body["cut"] == true { 2 } else { 1 };
                clipboard_data(format, &effect.to_le_bytes())?;
                Ok(json!({"ok":true,"count":paths.len()}))
            } else {
                let _guard = clipboard_open()?;
                let data = GetClipboardData(15).map_err(|_| {
                    "Clipboard chưa có file. Copy file trong Explorer hoặc Windows trước."
                        .to_string()
                })?;
                let drop = HDROP(data.0);
                let count = DragQueryFileW(drop, u32::MAX, None);
                if count > 5000 {
                    return Err("Clipboard có quá nhiều file.".into());
                }
                let mut paths = vec![];
                for i in 0..count {
                    let len = DragQueryFileW(drop, i, None);
                    let mut buf = vec![0u16; len as usize + 1];
                    DragQueryFileW(drop, i, Some(&mut buf));
                    paths.push(win_fs::from_wide_slice(&buf));
                }
                let format = RegisterClipboardFormatW(PCWSTR(
                    win_fs::to_wide("Preferred DropEffect").as_ptr(),
                ));
                let mut cut = false;
                if let Ok(effect) = GetClipboardData(format) {
                    let memory = HGLOBAL(effect.0);
                    let ptr = GlobalLock(memory);
                    if !ptr.is_null() {
                        cut = std::ptr::read_unaligned(ptr.cast::<u32>()) & 2 != 0;
                        let _ = GlobalUnlock(memory);
                    }
                }
                Ok(json!({"ok":true,"paths":paths,"cut":cut}))
            }
        }
    })();
    result.unwrap_or_else(|e| json!({"ok":false,"error":e}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn user_preferences_migrate_once_and_keep_users_and_local_build_separate() {
        let dir = std::env::temp_dir().join(format!("explorer-prefs-{}", uuid::Uuid::new_v4()));
        let a = preferences_under(&dir.join("user-a"), true);
        let b = preferences_under(&dir.join("user-b"), true);
        let production = preferences_under(&dir.join("user-a"), false);
        let legacy =
            json!({"path":"C:\\Lab","preview":false,"columnWidths":{"name":420}}).to_string();
        let first = read_preferences_at(&a, &legacy);
        assert_eq!(first["previewWidth"], 310);
        assert_eq!(first["columnWidths"]["name"], 420);
        assert!(a.exists());
        let columns = json!([48, 42, 456, 130, 60, 128, 80]);
        let with_table = merge_preferences(&first, &json!({"fileTableWidths": columns})).unwrap();
        let changed =
            merge_preferences(&with_table, &json!({"previewWidth":640,"preview":true})).unwrap();
        crate::storage::atomic_write(&a, changed.to_string().as_bytes()).unwrap();
        assert_eq!(read_preferences_at(&a, "{}")["previewWidth"], 640);
        assert_eq!(read_preferences_at(&a, "{}")["fileTableWidths"], columns);
        assert_eq!(changed["columnWidths"]["name"], 420);
        assert!(read_preferences_at(&b, "{}")["fileTableWidths"].is_null());
        assert!(read_preferences_at(&production, "{}")["fileTableWidths"].is_null());
        assert!(normalize_preferences(&json!({"fileTableWidths":[1,2]})).unwrap()["fileTableWidths"].is_null());
        assert_eq!(read_preferences_at(&a, "{}")["path"], "C:\\Lab");
        assert_eq!(read_preferences_at(&b, "{}")["previewWidth"], 310);
        assert_eq!(read_preferences_at(&production, "{}")["previewWidth"], 310);
        assert_eq!(
            merge_preferences(&changed, &json!({"view":"icons"})).unwrap()["previewWidth"],
            640
        );
        assert_eq!(
            merge_preferences(&changed, &json!({"previewWidth":9000})).unwrap()["previewWidth"],
            1000
        );
        assert_eq!(
            merge_preferences(&changed, &json!({"previewWidth":0})).unwrap()["previewWidth"],
            220
        );
        assert!(merge_preferences(&changed, &json!({"path":"C:relative"})).is_err());
        assert!(merge_preferences(&changed, &json!(null)).is_err());
        assert!(!merge_preferences(&changed, &json!({"unknown":"ignored"}))
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("unknown"));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn windows_names_and_root_guards() {
        for name in [
            "CON", "nul.txt", "LPT1.log", "COM9", "a/b", "a\\b", ".", "..", "a.", "a ", "a:stream",
        ] {
            assert!(!valid_name(name), "{name}");
        }
        assert!(valid_name("Biên bản 26-086259.pdf"));
        assert!(checked_path("C:relative").is_err());
        assert!(checked_path(r"\\.\PhysicalDrive0").is_err());
        assert!(checked_path(r"C:\Lab\a:stream").is_err());
        assert!(checked_path(r"\\server\share\Lab").is_ok());
        assert!(sources(&json!({"paths":["C:\\"]})).is_err());
    }
    #[test]
    fn compact_folder_keeps_timestamps_and_link_flags() {
        assert!(valid_sample_code("26-086402"));
        for invalid in [
            "26-08640",
            "26-0864020",
            "26-08/402",
            "../26-001",
            "26-08*402",
        ] {
            assert!(!valid_sample_code(invalid));
        }
        let path = Path::new(r"Y:\Sample Code 2026");
        let mut dir = rustyfiles::Entry {
            name: "26-086402".into(),
            kind: rustyfiles::EntryKind::Dir,
            size: 0,
            created_ms: 123,
            modified_ms: 456,
            attrs: rustyfiles::attrs::DIRECTORY,
            link: false,
        };
        assert_eq!(
            listing_entry(path, dir.clone(), true),
            json!(["26-086402", 123, 456])
        );
        assert_eq!(
            listing_entry(path, dir.clone(), false)["path"],
            json!(path.join(&dir.name))
        );
        dir.attrs |= rustyfiles::attrs::REPARSE_POINT;
        assert_eq!(listing_entry(path, dir, true)["reparse"], true);
    }

    #[test]
    fn inline_page_can_be_drained_without_skips_or_duplicate_requests() {
        let dir = std::env::temp_dir().join(format!("inline-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for count in [0, 65] {
            for i in 0..count {
                std::fs::write(dir.join(format!("{i}.txt")), b"test").unwrap();
            }
            let start = start(json!({"path":dir, "waitForBatch":true}));
            let id = start["jobId"].as_str().unwrap();
            let mut page = start["initial"].clone();
            let mut names = std::collections::HashSet::new();
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            loop {
                for event in page["events"].as_array().unwrap() {
                    for item in event["items"].as_array().unwrap() {
                        assert!(names.insert(item["name"].as_str().unwrap().to_owned()));
                    }
                }
                if page["done"] == true && page["hasMore"] == false {
                    assert_eq!(page["result"]["ok"], true);
                    assert_eq!(page["result"]["count"], count);
                    break;
                }
                assert!(Instant::now() < deadline);
                assert_ne!(start["released"], true);
                page = status(
                    id,
                    Some(page["cursor"].as_u64().unwrap() as usize),
                    false,
                    false,
                );
            }
            assert_eq!(names.len(), count);
            if start["released"] == true {
                assert!(reads().get(id).is_none());
            } else {
                release(&json!({"id":id}));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sample_lookup_returns_only_an_existing_exact_folder() {
        let dir = std::env::temp_dir().join(format!("sample-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("26-086402")).unwrap();
        std::fs::write(dir.join("26-086403"), b"file").unwrap();
        for code in ["26-086402", "26-086403", "26-086404"] {
            let start = start(json!({"path":dir,"sampleCode":code}));
            let id = start["jobId"].as_str().unwrap();
            let timeout = Instant::now() + std::time::Duration::from_secs(5);
            loop {
                let reply = status(id, Some(0), false, false);
                if reply["done"] == true {
                    assert_eq!(reply["result"]["ok"], true);
                    let item = &reply["result"]["item"];
                    if code == "26-086402" {
                        assert_eq!(item["path"], json!(dir.join(code)));
                    } else {
                        assert!(item.is_null());
                    }
                    break;
                }
                assert!(Instant::now() < timeout);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            release(&json!({"id":id}));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "Read-only measurement on TENTAMUS_EXPLORER_BENCH_DIR"]
    fn measure_folder_payload() {
        let dir = checked_path(&std::env::var("TENTAMUS_EXPLORER_BENCH_DIR").unwrap()).unwrap();
        let mut full = 0;
        let mut compact = 0;
        let mut sample = None;
        let count = rustyfiles::listing::list_dir(&dir, 256, &|| false, &mut |batch| {
            for e in batch {
                if e.is_dir() && valid_sample_code(&e.name) && !e.link {
                    sample = Some(e.name.clone());
                }
                full += serde_json::to_vec(&listing_entry(&dir, e.clone(), false)).unwrap().len();
                compact += serde_json::to_vec(&listing_entry(&dir, e, true)).unwrap().len();
            }
        }).unwrap();
        println!("entries={count} full_bytes={full} compact_bytes={compact}");
        if let Some(code) = sample {
            let start = Instant::now();
            let item = rustyfiles::listing::stat_entry(&dir, &code).unwrap().unwrap();
            assert_eq!(item.name, code);
            println!("exact_lookup_ms={}", start.elapsed().as_millis());
        }
    }

    #[test]
    fn listing_keeps_folders_and_does_not_recurse() {
        let dir = std::env::temp_dir().join(format!("tentamus-explorer-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("child")).unwrap();
        std::fs::write(dir.join("child/inside.txt"), "child").unwrap();
        std::fs::write(dir.join("report.pdf"), "demo").unwrap();
        let mut entries = vec![];
        rustyfiles::listing::list_dir(&dir, 16, &|| false, &mut |batch| entries.extend(batch))
            .unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|e| e.is_dir()));
        assert!(!entries.iter().any(|e| e.name == "inside.txt"));
        assert_eq!(
            direct_count(&dir, false, &crate::scan_task::Cancellation::default()).unwrap(),
            1
        );
        let cancelled = crate::scan_task::Cancellation::default();
        cancelled.cancel();
        assert!(direct_count(&dir, false, &cancelled).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
