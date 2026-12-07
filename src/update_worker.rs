#![windows_subsystem = "windows"]
#[allow(dead_code)]
mod installer_core;
#[allow(dead_code)]
mod version_store;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    time::Duration,
};
use version_store::{hash_file, MAIN};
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
            for child in ["restore", "recover"] {
                let _ = fs::remove_dir_all(dir.join(child));
            }
            outcome?;
        }
        _ => bail!("Tham số không hợp lệ"),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}
