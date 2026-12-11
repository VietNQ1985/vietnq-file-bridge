//! Verified file updates. Runtime/model archives are reused across releases.
use crate::version_store::{self as history, Entry, LAUNCHER, MAIN, UPDATER};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::Path,
    time::Duration,
};

const LIMIT: u64 = 1024 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Archive {
    pub name: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatchFile {
    #[serde(flatten)]
    pub entry: Entry,
    pub archive: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub version: String,
    pub repo: String,
    pub files: Vec<PatchFile>,
    pub archives: Vec<Archive>,
}
#[derive(Debug, Serialize)]
pub struct Plan {
    pub bytes: u64,
    pub changed_files: usize,
    pub reused_files: usize,
    pub archives: Vec<String>,
}
impl Plan {
    pub fn fingerprint(&self) -> Result<String> {
        use sha2::{Digest, Sha256};
        Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(self)?)))
    }
}
fn hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn entries_ok(files: &[Entry]) -> Result<()> {
    ensure!(
        !files.is_empty() && files.len() < 4096,
        "Danh mục bản vá không hợp lệ"
    );
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for f in files {
        ensure!(
            history::owned(&f.path)
                && f.install
                && hex(&f.sha256)
                && f.bytes <= LIMIT
                && seen.insert(f.path.to_ascii_lowercase()),
            "File bản vá không hợp lệ: {}",
            f.path
        );
        total = total.checked_add(f.bytes).context("Bản vá quá lớn")?;
        ensure!(total <= LIMIT, "Bản vá quá lớn");
    }
    for required in [
        MAIN,
        LAUNCHER,
        UPDATER,
        "Tentamus_Lab_Assistant_Extension/manifest.json",
        "Tentamus_Lab_Assistant_Extension/update-state.json",
        "Tentamus_Lab_Assistant_Extension/arito_hook.js",
        "Tentamus_Lab_Assistant_Extension/m1a_dkkn.js",
    ] {
        ensure!(
            files.iter().any(|f| f.path == required),
            "Thiếu file bắt buộc: {required}"
        );
    }
    Ok(())
}
pub fn installed(root: &Path) -> Result<()> {
    history::plain(root)?;
    ensure!(
        root.parent().is_some(),
        "Không dùng thư mục gốc ổ đĩa để cập nhật"
    );
    let p = root.join("installed-files.json");
    history::plain(&p)?;
    let r = history::jsonfile(&p)?;
    ensure!(
        fs::canonicalize(root)?
            == fs::canonicalize(
                r["installDirectory"]
                    .as_str()
                    .context("Thiếu thư mục cài")?
            )?,
        "Sai thư mục cài đặt"
    );
    ensure!(
        r["version"].as_str().and_then(history::version).is_some() && root.join(MAIN).is_file(),
        "Hãy cài ứng dụng trước khi dùng bản vá"
    );
    Ok(())
}
impl Manifest {
    pub fn parse(raw: &[u8], repo: &str, version: &str) -> Result<Self> {
        ensure!(raw.len() <= 2_000_000, "Danh mục bản vá quá lớn");
        let text = std::str::from_utf8(raw)?.trim_start_matches('\u{feff}');
        let m: Self = serde_json::from_str(text)?;
        ensure!(
            m.format == 1
                && m.repo.eq_ignore_ascii_case(repo)
                && m.version == version
                && history::version(version).is_some(),
            "Bản vá không khớp bản phát hành"
        );
        let parts: Vec<_> = repo.split('/').collect();
        ensure!(
            parts.len() == 2
                && parts.iter().all(|p| !p.is_empty()
                    && *p != "."
                    && *p != ".."
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))),
            "Kho bản vá không hợp lệ"
        );
        entries_ok(&m.files.iter().map(|f| f.entry.clone()).collect::<Vec<_>>())?;
        ensure!(
            !m.archives.is_empty() && m.archives.len() < 256,
            "Danh sách gói vá không hợp lệ"
        );
        let prefix = format!("https://github.com/{}/releases/download/", m.repo);
        let mut names = HashSet::new();
        for a in &m.archives {
            let path = a
                .url
                .strip_prefix(&prefix)
                .context("Gói vá nằm ngoài kho GitHub đã chọn")?;
            let pair: Vec<_> = path.split('/').collect();
            ensure!(
                pair.len() == 2
                    && history::version(pair[0].strip_prefix('v').unwrap_or(pair[0])).is_some()
                    && pair[1] == a.name
                    && a.name.ends_with("_Files.zip")
                    && a.name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    && names.insert(a.name.clone())
                    && (1..=LIMIT).contains(&a.bytes)
                    && hex(&a.sha256),
                "Thông tin gói vá không hợp lệ"
            );
        }
        ensure!(
            m.archives.iter().map(|a| a.bytes).sum::<u64>() <= LIMIT,
            "Tổng dung lượng gói vá quá lớn"
        );
        ensure!(
            m.files.iter().all(|f| names.contains(&f.archive)),
            "Thiếu gói chứa file bản vá"
        );
        Ok(m)
    }
    pub fn plan(&self, root: &Path) -> Result<Plan> {
        installed(root)?;
        let mut needed = HashSet::new();
        let mut changed = 0;
        for f in &self.files {
            let p = root.join(&f.entry.path);
            history::plain(&p)?;
            let same = if p.is_file() {
                history::hash_file(&p)? == (f.entry.bytes, f.entry.sha256.clone())
            } else {
                false
            };
            if !same {
                changed += 1;
                needed.insert(f.archive.clone());
            }
        }
        let archives: Vec<_> = self
            .archives
            .iter()
            .filter(|a| needed.contains(&a.name))
            .collect();
        Ok(Plan {
            bytes: archives.iter().map(|a| a.bytes).sum(),
            changed_files: changed,
            reused_files: self.files.len() - changed,
            archives: archives.iter().map(|a| a.name.clone()).collect(),
        })
    }
    pub fn stage(&self, root: &Path, dst: &Path) -> Result<Plan> {
        self.stage_with(root, dst, download)
    }
    pub fn stage_with(
        &self,
        root: &Path,
        dst: &Path,
        get: impl FnMut(&Archive, &Path) -> Result<()>,
    ) -> Result<Plan> {
        self.stage_checked(root, dst, None, get)
    }
    pub fn stage_reviewed(&self, root: &Path, dst: &Path, plan_id: &str) -> Result<Plan> {
        self.stage_checked(root, dst, Some(plan_id), download)
    }
    pub fn stage_with_review(
        &self,
        root: &Path,
        dst: &Path,
        plan_id: &str,
        get: impl FnMut(&Archive, &Path) -> Result<()>,
    ) -> Result<Plan> {
        self.stage_checked(root, dst, Some(plan_id), get)
    }
    fn stage_checked(
        &self,
        root: &Path,
        dst: &Path,
        reviewed: Option<&str>,
        mut get: impl FnMut(&Archive, &Path) -> Result<()>,
    ) -> Result<Plan> {
        let plan = self.plan(root)?;
        if let Some(id) = reviewed {
            ensure!(
                plan.fingerprint()? == id,
                "Danh sách file hoặc dung lượng tải đã thay đổi. Hãy kiểm tra cập nhật lại."
            );
        }
        history::plain(dst)?;
        fs::create_dir(dst)?;
        let cache = dst.join(".archives");
        fs::create_dir(&cache)?;
        let archives: HashMap<_, _> = self.archives.iter().map(|a| (a.name.clone(), a)).collect();
        for name in &plan.archives {
            let a = archives[name];
            let target = cache.join(name);
            get(a, &target)?;
            ensure!(
                history::hash_file(&target)? == (a.bytes, a.sha256.clone()),
                "Gói vá sai SHA-256: {name}"
            );
            let mut zip = zip::ZipArchive::new(File::open(target)?)?;
            ensure!(zip.len() < 4096, "Gói vá chứa quá nhiều file");
            let mut seen = HashSet::new();
            let mut total = 0u64;
            for i in 0..zip.len() {
                let f = zip.by_index(i)?;
                let name = f.name()?;
                ensure!(
                    !f.is_dir()
                        && history::owned(&name)
                        && seen.insert(name.to_ascii_lowercase())
                        && f.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),
                    "Gói vá chứa đường dẫn không hợp lệ"
                );
                total = total.checked_add(f.size()).context("Gói vá quá lớn")?;
                ensure!(total <= LIMIT, "Gói vá quá lớn");
            }
        }
        for f in &self.files {
            let to = dst.join(&f.entry.path);
            history::plain(&to)?;
            fs::create_dir_all(to.parent().unwrap())?;
            // Check again: an unchanged local file may have changed during download.
            let from = root.join(&f.entry.path);
            history::plain(&from)?;
            let same = from.is_file()
                && history::hash_file(&from)? == (f.entry.bytes, f.entry.sha256.clone());
            if same {
                fs::copy(&from, &to)?;
            } else {
                let archive = cache.join(&f.archive);
                ensure!(
                    archive.is_file(),
                    "File trên máy thay đổi trong khi tải. Hãy thử cập nhật lại."
                );
                let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
                let mut src = zip.by_name(&f.entry.path)?;
                ensure!(src.size() == f.entry.bytes, "Sai kích thước file bản vá");
                let mut out = File::create_new(&to)?;
                let n = std::io::copy(&mut src.by_ref().take(f.entry.bytes + 1), &mut out)?;
                ensure!(n == f.entry.bytes, "Sai kích thước giải nén");
                out.sync_all()?;
            }
            ensure!(
                history::hash_file(&to)? == (f.entry.bytes, f.entry.sha256.clone()),
                "File bản vá không khớp: {}",
                f.entry.path
            );
        }
        fs::remove_dir_all(cache)?;
        let entries: Vec<_> = self.files.iter().map(|f| f.entry.clone()).collect();
        fs::write(
            dst.join("package-manifest.json"),
            serde_json::to_vec(&json!({"version":self.version,"edition":"Patch","files":entries}))?,
        )?;
        Ok(plan)
    }
}
pub fn download(a: &Archive, to: &Path) -> Result<()> {
    let r = ureq::get(&a.url)
        .set("User-Agent", "Tentamus-Lab-Assistant")
        .timeout(Duration::from_secs(300))
        .call()?;
    let mut f = File::create_new(to)?;
    let n = std::io::copy(&mut r.into_reader().take(a.bytes + 1), &mut f)?;
    ensure!(n == a.bytes, "Sai kích thước gói vá");
    f.sync_all()?;
    Ok(())
}
pub fn verify_payload(dst: &Path, expected: &str) -> Result<()> {
    history::plain(dst)?;
    let p = dst.join("package-manifest.json");
    history::plain(&p)?;
    ensure!(fs::metadata(&p)?.len() <= 2_000_000, "Danh mục quá lớn");
    let m = history::jsonfile(&p)?;
    ensure!(
        m["version"] == expected && history::version(expected).is_some(),
        "Sai phiên bản bản vá"
    );
    let files: Vec<Entry> = serde_json::from_value(m["files"].clone())?;
    entries_ok(&files)?;
    for f in files {
        let p = dst.join(&f.path);
        history::plain(&p)?;
        ensure!(
            history::hash_file(&p)? == (f.bytes, f.sha256),
            "File staging đã thay đổi"
        );
    }
    Ok(())
}
