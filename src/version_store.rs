//! Per-installation, content-addressed program backups. Receipts are published last.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File},
    io::{Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub const MAIN: &str = "Tentamus Lab Assistant.exe";
pub const LAUNCHER: &str = "Tentamus Lab Assistant Launcher.exe";
pub const UPDATER: &str = "Tentamus Lab Assistant Updater.exe";
const MAX: u64 = 1024 * 1024 * 1024;
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub install: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub version: String,
    #[serde(rename = "createdAt")]
    pub created: i64,
    pub bytes: u64,
    pub files: Vec<Entry>,
}
pub fn jsonfile(p: &Path) -> Result<Value> {
    let b = fs::read_to_string(p)?;
    Ok(serde_json::from_str(b.trim_start_matches('\u{feff}'))?)
}
pub fn version(s: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let parts: Vec<_> = s.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        out[i] = p.parse().ok()?;
    }
    Some(out)
}
fn hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn path_ok(s: &str) -> bool {
    !s.is_empty()
        && s.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.ends_with([' ', '.'])
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || " ._-()+".contains(c))
                && !matches!(
                    p.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON" | "AUX" | "PRN" | "NUL" | "COM1" | "LPT1"
                )
        })
}
pub fn owned(s: &str) -> bool {
    path_ok(s)
        && (s == MAIN
            || s == LAUNCHER
            || s == UPDATER
            || s.starts_with("NOTICES/")
            || s.starts_with("PDFRenamer/licenses/")
            || s.starts_with("PDFRenamer/tesseract-ocr/")
            || s.starts_with("PDFRenamer/local-ocr/")
            || s == "PDFRenamer/pdfium.dll"
            || s.starts_with("Tentamus_Lab_Assistant_Extension/"))
}
pub fn plain(p: &Path) -> Result<()> {
    for a in p.ancestors() {
        match fs::symlink_metadata(a) {
            Ok(m) => ensure!(
                m.file_attributes() & 0x400 == 0,
                "Thư mục hoặc file là liên kết: {}",
                a.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
fn hash_io(r: &mut impl Read, w: &mut impl Write) -> Result<(u64, String)> {
    let mut h = Sha256::new();
    let mut n = 0;
    let mut b = [0; 65536];
    loop {
        let count = r.read(&mut b)?;
        if count == 0 {
            break;
        }
        n += count as u64;
        ensure!(n <= MAX, "File vượt giới hạn 1 GB");
        h.update(&b[..count]);
        w.write_all(&b[..count])?;
    }
    Ok((n, format!("{:x}", h.finalize())))
}
pub fn hash_file(p: &Path) -> Result<(u64, String)> {
    hash_io(&mut File::open(p)?, &mut std::io::sink())
}
pub fn store(root: &Path) -> PathBuf {
    root.join("VersionHistory")
}
fn key(version: &str, files: &[Entry]) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(version, files))?)
    ))
}
pub fn save(root: &Path, to: &Path) -> Result<Snapshot> {
    let base = store(to);
    plain(&base)?;
    let objects = base.join("objects");
    plain(&objects)?;
    fs::create_dir_all(&objects)?;
    let rp = root.join("installed-files.json");
    plain(&rp)?;
    let receipt = jsonfile(&rp)?;
    let ver = receipt["version"]
        .as_str()
        .context("Thiếu phiên bản đã cài")?;
    ensure!(version(ver).is_some(), "Phiên bản không hợp lệ");
    ensure!(
        fs::canonicalize(root)?
            == fs::canonicalize(
                receipt["installDirectory"]
                    .as_str()
                    .context("Thiếu thư mục cài")?
            )?,
        "Sai thư mục trong thông tin cài đặt"
    );
    let mut files = vec![];
    let mut total = 0;
    let arr = receipt["files"]
        .as_array()
        .context("Không có danh sách file cài đặt")?;
    ensure!(arr.len() < 4096, "Quá nhiều file");
    let mut seen = HashSet::new();
    for raw in arr {
        let rel = raw
            .as_str()
            .context("Sai tên file trong danh sách cài đặt")?
            .replace('\\', "/");
        ensure!(path_ok(&rel), "Đường dẫn file không hợp lệ");
        if !owned(&rel) {
            continue;
        }
        ensure!(seen.insert(rel.to_ascii_lowercase()), "Trùng tên file");
        let p = root.join(&rel);
        plain(&p)?;
        // A patch may be repairing a missing optional runtime/model. Back up
        // available files; the required executable/launcher/manifest checks below
        // still prevent an unusable snapshot being published.
        if !p.try_exists()? {
            continue;
        }
        let (n, h) = hash_file(&p).with_context(|| format!("Không đọc được {rel}"))?;
        total += n;
        ensure!(total <= MAX, "Bản lưu vượt 1 GB");
        let obj = objects.join(&h);
        plain(&obj)?;
        if !obj.exists() || hash_file(&obj)? != (n, h.clone()) {
            let tmp = objects.join(uuid::Uuid::new_v4().to_string());
            let result = (|| -> Result<()> {
                let mut dst = File::create_new(&tmp)?;
                ensure!(
                    hash_io(&mut File::open(&p)?, &mut dst)? == (n, h.clone()),
                    "File thay đổi trong khi sao lưu"
                );
                dst.sync_all()?;
                drop(dst);
                fs::rename(&tmp, &obj)?;
                Ok(())
            })();
            let _ = fs::remove_file(&tmp);
            result?;
        }
        files.push(Entry {
            path: rel,
            bytes: n,
            sha256: h,
            install: true,
        });
    }
    ensure!(
        files.iter().any(|x| x.path == MAIN)
            && files.iter().any(|x| x.path == LAUNCHER)
            && files
                .iter()
                .any(|x| x.path == "Tentamus_Lab_Assistant_Extension/manifest.json"),
        "Thiếu EXE, launcher hoặc extension trong bản cài"
    );
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let id = key(ver, &files)?;
    if let Ok(old) = load(to, &id) {
        return Ok(old);
    }
    let snap = Snapshot {
        id: id.clone(),
        version: ver.into(),
        files,
        bytes: total,
        created: chrono::Utc::now().timestamp_millis(),
    };
    let tmp = base.join(format!("{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&tmp, serde_json::to_vec(&snap)?)?;
    let dst = base.join(format!("{id}.json"));
    plain(&dst)?;
    fs::rename(tmp, dst)?;
    Ok(snap)
}
pub fn load(root: &Path, id: &str) -> Result<Snapshot> {
    ensure!(hex(id), "Mã bản lưu không hợp lệ");
    let p = store(root).join(format!("{id}.json"));
    plain(&p)?;
    ensure!(fs::metadata(&p)?.len() < 2_000_000, "Danh mục quá lớn");
    let s: Snapshot = serde_json::from_reader(File::open(p)?)?;
    ensure!(
        s.id == id
            && version(&s.version).is_some()
            && s.files.len() < 4096
            && key(&s.version, &s.files)? == id
            && s.files
                .iter()
                .all(|f| owned(&f.path) && hex(&f.sha256) && f.install),
        "Danh mục bản lưu bị hỏng"
    );
    Ok(s)
}
pub fn list(root: &Path) -> Result<Value> {
    let p = store(root);
    plain(&p)?;
    let mut rows = vec![];
    let mut damaged = 0;
    if p.exists() {
        for entry in fs::read_dir(p)? {
            let path = entry?.path();
            if path.extension() != Some(OsStr::new("json")) {
                continue;
            }
            let Some(id) = path.file_stem().and_then(OsStr::to_str) else {
                continue;
            };
            match load(root, id) {
                Ok(s) => rows.push(
                    json!({"id":s.id,"version":s.version,"createdAt":s.created,"bytes":s.bytes}),
                ),
                Err(_) => damaged += 1,
            };
        }
    }
    rows.sort_by_key(|v| std::cmp::Reverse(v["createdAt"].as_i64()));
    Ok(json!({"ok":true,"versions":rows,"damaged":damaged}))
}
pub fn stage(root: &Path, id: &str, dst: &Path) -> Result<Snapshot> {
    let s = load(root, id)?;
    plain(dst)?;
    fs::create_dir(dst)?;
    let mut total = 0;
    for f in &s.files {
        let obj = store(root).join("objects").join(&f.sha256);
        plain(&obj)?;
        let p = dst.join(&f.path);
        fs::create_dir_all(p.parent().unwrap())?;
        let (n, h) = hash_io(&mut File::open(obj)?, &mut File::create_new(p)?)?;
        if n != f.bytes || h != f.sha256 {
            bail!("Bản lưu bị hỏng tại {}", f.path);
        }
        total += n;
        ensure!(total <= MAX, "Bản lưu quá lớn");
    }
    fs::write(
        dst.join("package-manifest.json"),
        serde_json::to_vec(&json!({"version":s.version,"edition":"Khôi phục","files":s.files}))?,
    )?;
    Ok(s)
}
