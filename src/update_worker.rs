#![windows_subsystem = "windows"]
#[allow(dead_code)]
mod installer_core;
#[allow(dead_code)]
mod patch_update;
#[allow(dead_code)]
mod version_store;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Read, Seek, SeekFrom},
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    time::Duration,
};
use version_store::{hash_file, MAIN};
const PATCH_MAGIC: &[u8; 16] = b"TENTAMUSPATCH001";
struct Bundle {
    manifest: patch_update::Manifest,
    archives: HashMap<String, Vec<u8>>,
}
fn bundle() -> Result<Bundle> {
    let mut exe = fs::File::open(std::env::current_exe()?)?;
    let size = exe.metadata()?.len();
    ensure!(size >= 24, "Gói vá không hợp lệ");
    exe.seek(SeekFrom::End(-24))?;
    let mut footer = [0; 24];
    exe.read_exact(&mut footer)?;
    ensure!(
        &footer[8..] == PATCH_MAGIC,
        "File này không có dữ liệu bản vá"
    );
    let len = u64::from_le_bytes(footer[..8].try_into()?);
    ensure!(
        (1..=256_000_000).contains(&len) && len < size - 24,
        "Kích thước bản vá không hợp lệ"
    );
    exe.seek(SeekFrom::Start(size - 24 - len))?;
    let mut raw = vec![0; len as usize];
    exe.read_exact(&mut raw)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(raw))?;
    let mut data = Vec::new();
    zip.by_name("update.json")?
        .take(2_000_001)
        .read_to_end(&mut data)?;
    let meta: Value = serde_json::from_slice(&data)?;
    let manifest = patch_update::Manifest::parse(
        &data,
        meta["repo"].as_str().context("repo")?,
        meta["version"].as_str().context("version")?,
    )?;
    let mut archives = HashMap::new();
    for a in &manifest.archives {
        if let Ok(mut f) = zip.by_name(&format!("archives/{}", a.name)) {
            ensure!(a.bytes <= 256_000_000, "Gói nhúng quá lớn");
            ensure!(f.size() == a.bytes, "Sai kích thước gói nhúng");
            let mut bytes = Vec::new();
            f.by_ref().take(a.bytes + 1).read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() as u64 == a.bytes
                    && format!("{:x}", Sha256::digest(&bytes)) == a.sha256,
                "Gói nhúng chưa hoàn chỉnh hoặc sai SHA-256"
            );
            archives.insert(a.name.clone(), bytes);
        }
    }
    Ok(Bundle { manifest, archives })
}
fn stage_bundle_reviewed(
    b: &Bundle,
    root: &Path,
    dst: &Path,
    plan_id: &str,
) -> Result<patch_update::Plan> {
    b.manifest.stage_with_review(root, dst, plan_id, |a, to| {
        if let Some(bytes) = b.archives.get(&a.name) {
            fs::write(to, bytes)?;
            Ok(())
        } else {
            patch_update::download(a, to)
        }
    })
}
fn stage_bundle(b: &Bundle, root: &Path, dst: &Path) -> Result<patch_update::Plan> {
    stage_bundle_reviewed(b, root, dst, &b.manifest.plan(root)?.fingerprint()?)
}
fn dialog(message: &str, confirm: bool) -> bool {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{MessageBoxW, IDOK, MB_ICONINFORMATION, MB_OK, MB_OKCANCEL},
        },
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(wide(message).as_ptr()),
            PCWSTR(wide("Cập nhật Tentamus Lab Assistant").as_ptr()),
            if confirm {
                MB_OKCANCEL | MB_ICONINFORMATION
            } else {
                MB_OK | MB_ICONINFORMATION
            },
        ) == IDOK
    }
}
fn bootstrap(root: Option<&str>) -> Result<()> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    let b = bundle()?;
    let registered = installer_core::read_reg_string(
        HKEY_CURRENT_USER,
        r"Software\VietNQFileTool",
        "InstallDir",
    );
    let root = std::path::PathBuf::from(root.map(str::to_owned).or(registered).context(
        "Không tìm thấy bản cài hiện có. Hãy mở ứng dụng hoặc dùng bộ Setup cho máy mới.",
    )?);
    let root = installer_core::normalize_dir(&root);
    patch_update::installed(&root)?;
    let current = version_store::jsonfile(&root.join("installed-files.json"))?;
    ensure!(
        current["version"].as_str().and_then(version_store::version)
            < version_store::version(&b.manifest.version),
        "Ứng dụng đã ở phiên bản này hoặc mới hơn"
    );
    let plan = b.manifest.plan(&root)?;
    let text=format!("Cập nhật lên v{}\nThư mục: {}\nThay {} file, dùng lại {} file trên máy.\n\nHãy lưu công việc trước khi bấm OK. Ứng dụng sẽ đóng và mở lại. Cấu hình và API key được giữ.\nGói OCR đã có sẽ được dùng lại; chỉ tải thêm nếu thiếu hoặc thay đổi.",b.manifest.version,root.display(),plan.changed_files,plan.reused_files);
    if !dialog(&text, true) {
        return Ok(());
    }
    let dir = std::env::temp_dir().join(format!("TentamusUpdate-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir)?;
    let mut stopped = false;
    let result = (|| -> Result<()> {
        stage_bundle_reviewed(&b, &root, &dir.join("package"), &plan.fingerprint()?)?;
        let before = version_store::save(&root, &root)?;
        let plan = json!({"action":"patch","pid":0,"before":before.id,"version":b.manifest.version,"packageHash":hash_file(&dir.join("package/package-manifest.json"))?.1});
        fs::write(dir.join("plan.json"), serde_json::to_vec(&plan)?)?;
        fs::copy(
            dir.join("package").join(version_store::UPDATER),
            dir.join("updater.exe"),
        )?;
        installer_core::stop_processes_matching_paths(&[root.join(MAIN)], 15_000)?;
        stopped = true;
        Command::new(dir.join("updater.exe"))
            .arg("--apply")
            .arg(&root)
            .current_dir(&dir)
            .spawn()?;
        Ok(())
    })();
    if result.is_err() {
        if stopped {
            let _ = launch(&root);
        }
        let _ = fs::remove_dir_all(&dir);
    }
    result
}
fn restore(root: &Path, id: &str, temp: &Path) -> Result<()> {
    fs::create_dir(temp)?;
    let payload = temp.join("package");
    version_store::stage(root, id, &payload)?;
    installer_core::run_restore(root, &payload)
}
fn launch(root: &Path) -> Result<()> {
    Command::new(root.join(MAIN)).current_dir(root).spawn()?;
    Ok(())
}
fn health(root: &Path, expected: &str) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < end {
        if let Ok(r) = ureq::get("http://127.0.0.1:47892/api/ping")
            .timeout(Duration::from_millis(650))
            .call()
        {
            if let Ok(v) = r.into_json::<Value>() {
                if v["version"] == expected
                    && v["installDirectory"]
                        .as_str()
                        .and_then(|s| fs::canonicalize(s).ok())
                        == fs::canonicalize(root).ok()
                {
                    return true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(180));
    }
    false
}
fn wait(pid: u32) -> Result<()> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                let r = WaitForSingleObject(h, 30000);
                let _ = CloseHandle(h);
                ensure!(r.0 == 0, "Ứng dụng vẫn đang chạy");
            }
            Err(e) if e.code().0 as u32 == 0x80070057 => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
fn run_plan(root: &Path, dir: &Path, plan: &Value) -> Result<()> {
    wait(plan["pid"].as_u64().context("PID")? as u32)?;
    let backup = plan["before"].as_str().context("backup")?;
    let result = (|| -> Result<()> {
        match plan["action"].as_str() {
            Some("patch") => {
                let payload = dir.join("package");
                ensure!(
                    hash_file(&payload.join("package-manifest.json"))?.1
                        == plan["packageHash"].as_str().unwrap_or(""),
                    "Danh mục bản vá đã thay đổi"
                );
                patch_update::verify_payload(
                    &payload,
                    plan["version"].as_str().context("version")?,
                )?;
                installer_core::run_restore(root, &payload)?;
            }
            Some("install") => {
                let setup = dir.join("Setup.exe");
                ensure!(
                    hash_file(&setup)?.1 == plan["hash"].as_str().unwrap_or(""),
                    "Sai SHA-256 của bộ cài"
                );
                let status = Command::new(setup)
                    .arg("/S")
                    .raw_arg(format!("/D={}", root.display()))
                    .current_dir(dir)
                    .status()?;
                ensure!(status.success(), "Setup trả về mã {:?}", status.code());
            }
            Some("rollback") => {
                restore(
                    root,
                    plan["id"].as_str().context("id")?,
                    &dir.join("restore"),
                )?;
            }
            _ => bail!("Sai thao tác cập nhật"),
        }
        launch(root)?;
        ensure!(
            health(root, plan["version"].as_str().context("version")?),
            "Ứng dụng chưa xác nhận phiên bản mới"
        );
        Ok(())
    })();
    if let Err(error) = result {
        // Stop only an instance of this exact executable before recovering the saved files.
        let path = root.join(MAIN);
        installer_core::stop_processes_matching_paths(&[path], 15_000)
            .with_context(|| format!("{error}; không dừng được chương trình để phục hồi"))?;
        let recovery = restore(root, backup, &dir.join("recover")).and_then(|()| launch(root));
        match recovery {
            Ok(()) => bail!("{} · Đã phục hồi bản trước thao tác.", error),
            Err(e) => bail!("{} · Lỗi phục hồi: {}", error, e),
        }
    }
    Ok(())
}
fn run(args: &[String]) -> Result<()> {
    match args {
        [] => bootstrap(None)?,
        [cmd, root] if cmd == "--patch-root" => bootstrap(Some(root))?,
        [cmd] if cmd == "--verify-patch" => {
            let b = bundle()?;
            println!(
                "{}",
                json!({"version":b.manifest.version,"files":b.manifest.files.len(),"embeddedArchives":b.archives.len()})
            );
        }
        [cmd, root, to] if cmd == "--stage-patch" => {
            let b = bundle()?;
            let plan = stage_bundle(&b, Path::new(root), Path::new(to))?;
            patch_update::verify_payload(Path::new(to), &b.manifest.version)?;
            println!("{}", serde_json::to_string(&plan)?);
        }
        [cmd, root, payload] if cmd == "--apply-staged-stopped" => {
            let payload = Path::new(payload);
            let m = version_store::jsonfile(&payload.join("package-manifest.json"))?;
            patch_update::verify_payload(payload, m["version"].as_str().context("version")?)?;
            installer_core::run_restore(Path::new(root), payload)?;
        }
        [cmd] if cmd == "--version" => println!("{}", env!("CARGO_PKG_VERSION")),
        [cmd, root, to] if cmd == "--snapshot" => {
            let s = version_store::save(Path::new(root), Path::new(to))?;
            println!("{}", s.id);
        }
        [cmd, root, id] if cmd == "--restore-stopped" => {
            let root = Path::new(root);
            let temp =
                std::env::temp_dir().join(format!("TentamusRestore-{}", uuid::Uuid::new_v4()));
            let r = restore(root, id, &temp);
            if r.is_ok() {
                let _ = fs::remove_dir_all(&temp);
            }
            r?;
        }
        [cmd, root] if cmd == "--apply" => {
            let root = Path::new(root);
            let exe = std::env::current_exe()?;
            let dir = exe.parent().context("worker directory")?;
            let plan = version_store::jsonfile(&dir.join("plan.json"))?;
            ensure!(
                fs::canonicalize(dir.parent().context("temporary directory")?)?
                    == fs::canonicalize(std::env::temp_dir())?
                    && dir
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with("TentamusUpdate-")),
                "Sai thư mục giao dịch"
            );
            let outcome = run_plan(root, dir, &plan);
            let state = json!({"ok":outcome.is_ok(),"version":plan["version"],"message":outcome.as_ref().map(|_|"Đã hoàn tất và mở ứng dụng.".to_owned()).unwrap_or_else(|e|format!("{e:#}")),"at":chrono::Utc::now().timestamp_millis()});
            fs::write(
                version_store::store(root).join("last-result"),
                serde_json::to_vec(&state)?,
            )?;
            for child in ["Setup.exe", "plan.json"] {
                let _ = fs::remove_file(dir.join(child));
            }
            for child in ["restore", "recover", "package"] {
                let _ = fs::remove_dir_all(dir.join(child));
            }
            outcome?;
        }
        _ => bail!("Tham số không hợp lệ"),
    }
    Ok(())
}
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let Err(e) = run(&args) {
        if args.is_empty() || args.first().is_some_and(|s| s == "--patch-root") {
            dialog(&format!("Cập nhật chưa hoàn tất:\n{e:#}"), false);
        }
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}
