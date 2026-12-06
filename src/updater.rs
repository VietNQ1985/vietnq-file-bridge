use crate::{config, version_store as history};
use anyhow::{ensure, Context, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

static SERIAL: Mutex<()> = Mutex::new(());
static GATE: Mutex<(usize, bool)> = Mutex::new((0, false));
static CACHE: Mutex<Option<(String, Instant, Value)>> = Mutex::new(None);
pub struct Activity;
impl Drop for Activity {
    fn drop(&mut self) {
        GATE.lock().0 -= 1;
    }
}
pub fn activity() -> Option<Activity> {
    let mut g = GATE.lock();
    if g.1 {
        return None;
    }
    g.0 += 1;
    Some(Activity)
}
fn reply(r: Result<Value>) -> Value {
    r.unwrap_or_else(
        |e| json!({"ok":false,"error":format!("{e:#}"),"currentVersion":config::APP_VERSION}),
    )
}
fn repo_ok(repo: &str) -> bool {
    let p: Vec<_> = repo.split('/').collect();
    p.len() == 2
        && p.iter().all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn release(repo: &str, data: &Value) -> Result<Value> {
    let tag = data["tag_name"].as_str().context("GitHub thiếu tag")?;
    let latest = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    let ver = history::version(latest).context("Tag GitHub không phải phiên bản ổn định x.y.z")?;
    ensure!(
        data["prerelease"] != true && data["draft"] != true,
        "Bản phát hành chưa ổn định"
    );
    let prefix = format!("https://github.com/{repo}/releases/download/{tag}/");
    let asset = data["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| {
            let name = a["name"].as_str().unwrap_or("");
            let url = a["browser_download_url"].as_str().unwrap_or("");
            name.to_ascii_lowercase().ends_with("_setup.exe")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                && url.eq_ignore_ascii_case(&format!("{prefix}{name}"))
                && a["id"].as_u64().is_some()
                && a["size"]
                    .as_u64()
                    .is_some_and(|n| (10000..=1073741824).contains(&n))
        })
        .min_by_key(|a| {
            !a["name"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase()
                .ends_with("_lite_setup.exe")
        })
        .cloned()
        .unwrap_or(Value::Null);
    let proof = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(
            repo,
            tag,
            &data["id"],
            &data["body"],
            &asset["id"],
            &asset["size"],
            &asset["digest"],
            &asset["updated_at"]
        ))?)
    );
    let current = history::version(config::APP_VERSION).unwrap();
    Ok(
        json!({"ok":true,"repo":repo,"currentVersion":config::APP_VERSION,"latestVersion":latest,"tag":tag,"hasUpdate":ver>current,"localAhead":ver<current,"releaseNotes":data["body"],"htmlUrl":format!("https://github.com/{repo}/releases/tag/{tag}"),"publishedAt":data["published_at"],"assetName":asset["name"],"assetSize":asset["size"],"reviewId":proof,"downloadUrl":asset["browser_download_url"],"digest":asset["digest"],"checkedAt":chrono::Utc::now().timestamp_millis()}),
    )
}
fn fetch(force: bool) -> Result<Value> {
    let repo = config::get_github_repo();
    ensure!(repo_ok(&repo), "Kiểm tra lại tên kho GitHub trong Cấu hình");
    if !force {
        if let Some((r, t, v)) = CACHE.lock().as_ref() {
            if r == &repo && t.elapsed() < Duration::from_secs(600) {
                return Ok(v.clone());
            }
        }
    }
    let response = ureq::get(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))
    .set("User-Agent", "Tentamus-Lab-Assistant")
    .set("Accept", "application/vnd.github+json")
    .timeout(Duration::from_secs(12))
    .call()
    .context("Không đọc được GitHub Releases")?;
    let mut raw = Vec::new();
    response
        .into_reader()
        .take(2_000_001)
        .read_to_end(&mut raw)?;
    ensure!(raw.len() <= 2_000_000, "Release quá lớn");
    let value = release(&repo, &serde_json::from_slice(&raw)?)?;
    *CACHE.lock() = Some((repo, Instant::now(), value.clone()));
    Ok(value)
}
pub fn check_update(force: bool) -> Value {
    reply(fetch(force))
}
pub fn versions() -> Value {
    reply((|| {
        let root = config::base_dir();
        let mut v = history::list(&root)?;
        v["currentVersion"] = json!(config::APP_VERSION);
        v["lastResult"] =
            history::jsonfile(&history::store(&root).join("last-result")).unwrap_or(Value::Null);
        Ok(v)
    })())
}
pub fn save() -> Value {
    reply((|| {
        let _lock = SERIAL.try_lock().context("Đang xử lý phiên bản khác")?;
        ensure!(!GATE.lock().1, "Đang khởi động lại");
        let root = config::base_dir();
        let s = history::save(&root, &root)?;
        Ok(json!({"ok":true,"version":s.version,"id":s.id}))
    })())
}
fn download(release: &Value, to: &Path) -> Result<String> {
    let url = release["downloadUrl"]
        .as_str()
        .context("Release chưa có bộ cài Setup phù hợp")?;
    let n = release["assetSize"]
        .as_u64()
        .context("Thiếu kích thước bộ cài")?;
    let response = ureq::get(url)
        .set("User-Agent", "Tentamus-Lab-Assistant")
        .timeout(Duration::from_secs(300))
        .call()?;
    let mut file = fs::File::create_new(to)?;
    let written = std::io::copy(&mut response.into_reader().take(n + 1), &mut file)?;
    ensure!(n == written, "Sai kích thước bộ cài");
    file.sync_all()?;
    drop(file);
    let (_, h) = history::hash_file(to)?;
    if let Some(d) = release["digest"].as_str() {
        ensure!(
            d.eq_ignore_ascii_case(&format!("sha256:{h}")),
            "SHA-256 khác bản phát hành GitHub"
        );
    }
    Ok(h)
}
pub fn change(action: &str, body: &Value) -> Value {
    reply((|| {
        let _lock = SERIAL.try_lock().context("Đang xử lý phiên bản khác")?;
        ensure!(
            body["confirmed"] == true,
            "Hãy xác nhận phiên bản trong giao diện"
        );
        let root = config::base_dir();
        let worker = root.join("Tentamus Lab Assistant Updater.exe");
        ensure!(
            worker.is_file(),
            "Hãy cài bản Setup để dùng quản lý phiên bản"
        );
        {
            let g = GATE.lock();
            ensure!(
                !g.1 && g.0 == 0
                    && !crate::folder_scan::has_active()
                    && !crate::pdf_renamer::has_active()
                    && !crate::testing_records::has_active()
                    && !crate::raw_observations::has_active(),
                "Chờ thao tác đang chạy hoàn tất rồi thử lại"
            );
        }
        let dir = std::env::temp_dir().join(format!("TentamusUpdate-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir)?;
        let result = (|| -> Result<Value> {
            let mut plan = json!({"action":action,"pid":std::process::id()});
            if action == "install" {
                let r = fetch(true)?;
                ensure!(
                    r["hasUpdate"] == true && body["reviewId"] == r["reviewId"],
                    "Bản phát hành đã thay đổi. Hãy kiểm tra và xem lại changelog"
                );
                plan["version"] = r["latestVersion"].clone();
                plan["hash"] = json!(download(&r, &dir.join("Setup.exe"))?);
            } else {
                let id = body["id"].as_str().context("Chưa chọn bản lưu")?;
                let target = history::load(&root, id)?;
                ensure!(
                    target.version != config::APP_VERSION,
                    "Đây là phiên bản đang dùng"
                );
                let check = dir.join("verify");
                history::stage(&root, id, &check)?;
                fs::remove_dir_all(check)?;
                plan["version"] = json!(target.version);
                plan["id"] = json!(id);
            }
            let before = history::save(&root, &root)?;
            plan["before"] = json!(before.id);
            let copy = dir.join("updater.exe");
            fs::copy(worker, &copy)?;
            fs::write(dir.join("plan.json"), serde_json::to_vec(&plan)?)?;
            let mut gate = GATE.lock();
            ensure!(
                !gate.1
                    && gate.0 == 0
                    && !crate::folder_scan::has_active()
                    && !crate::pdf_renamer::has_active()
                    && !crate::testing_records::has_active()
                    && !crate::raw_observations::has_active(),
                "Chờ thao tác đang chạy hoàn tất rồi thử lại"
            );
            Command::new(copy)
                .arg("--apply")
                .arg(&root)
                .current_dir(&dir)
                .spawn()
                .context("Không mở được trình cập nhật")?;
            gate.1 = true;
            drop(gate);
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(900));
                std::process::exit(0)
            });
            Ok(
                json!({"ok":true,"version":plan["version"],"message":"Đã lưu bản hiện tại. Ứng dụng sẽ mở lại sau khi hoàn tất."}),
            )
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(dir);
        }
        result
    })())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviews_matching_lite_and_tracks_changed_notes() {
        let repo = "a/test";
        let tag = "v10.0.0";
        let asset = |name: &str, i: u64| json!({"name":name,"id":i,"size":12345,"browser_download_url":format!("https://github.com/{repo}/releases/download/{tag}/{name}")});
        let mut data = json!({"id":33,"tag_name":tag,"body":"changes","assets":[asset("x_Full_Setup.exe",2),asset("x_Lite_Setup.exe",3)]});
        let r = release(repo, &data).unwrap();
        assert_eq!(r["assetName"], "x_Lite_Setup.exe");
        assert_eq!(r["hasUpdate"], true);
        data["body"] = json!("edited");
        assert_ne!(release(repo, &data).unwrap()["reviewId"], r["reviewId"]);
        data["assets"][1]["browser_download_url"] = json!("https://other.invalid/setup.exe");
        assert_eq!(
            release(repo, &data).unwrap()["assetName"],
            "x_Full_Setup.exe"
        );
        assert!(!repo_ok("../evil"));
    }
}
