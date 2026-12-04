use crate::config;
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::process::Command;

fn parse_ver(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches('v').trim_start_matches('V');
    let parts: Vec<u32> = clean
        .split('.')
        .map(|p| {
            p.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        })
        .collect();
    (
        parts.first().copied().unwrap_or(0),
        parts.get(1).copied().unwrap_or(0),
        parts.get(2).copied().unwrap_or(0),
    )
}

pub fn check_update() -> Value {
    let repo = config::get_github_repo();
    if repo.is_empty() || !repo.contains('/') {
        return json!({
            "ok": false,
            "needRepo": true,
            "currentVersion": config::APP_VERSION,
            "error": "Chưa cấu hình GitHub Repo (vd: yourname/vietnq-file-bridge) trong phần Cấu hình."
        });
    }

    let url = format!("https://api.github.com/repos/{}/releases/latest", repo.trim());
    let resp = ureq::get(&url)
        .set("User-Agent", &format!("VietNQFileBridge/{}", config::APP_VERSION))
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .call();

    match resp {
        Ok(r) => match r.into_json::<Value>() {
            Ok(data) => {
                let tag = data["tag_name"].as_str().unwrap_or("").trim().to_string();
                let latest = tag.trim_start_matches('v').trim_start_matches('V').to_string();
                let html_url = data["html_url"].as_str().unwrap_or("").to_string();
                let notes = data["body"].as_str().unwrap_or("").to_string();

                let mut exe_url = String::new();
                let mut zip_url = String::new();
                if let Some(assets) = data["assets"].as_array() {
                    for a in assets {
                        let name = a["name"].as_str().unwrap_or("").to_ascii_lowercase();
                        let dl = a["browser_download_url"].as_str().unwrap_or("");
                        if name.ends_with(".exe") && exe_url.is_empty() {
                            exe_url = dl.to_string();
                        } else if name.ends_with(".zip") && zip_url.is_empty() {
                            zip_url = dl.to_string();
                        }
                    }
                }

                let cur_v = parse_ver(config::APP_VERSION);
                let lat_v = parse_ver(&latest);
                let has_update = lat_v > cur_v;

                json!({
                    "ok": true,
                    "repo": repo,
                    "currentVersion": config::APP_VERSION,
                    "latestVersion": latest,
                    "tag": tag,
                    "hasUpdate": has_update,
                    "releaseNotes": notes,
                    "htmlUrl": html_url,
                    "downloadUrl": if !zip_url.is_empty() { zip_url } else { exe_url }
                })
            }
            Err(e) => json!({ "ok": false, "error": format!("Lỗi đọc JSON GitHub: {}", e) }),
        },
        Err(e) => json!({ "ok": false, "error": format!("Không kiểm tra được GitHub Releases: {}", e) }),
    }
}

pub fn install_update(download_url: &str) -> Value {
    if download_url.trim().is_empty() {
        return json!({ "ok": false, "error": "Không có link tải bản cập nhật." });
    }
    let base = config::base_dir();
    let is_zip = download_url.to_ascii_lowercase().ends_with(".zip");
    let stage_file = base.join(if is_zip {
        "_update_pkg.zip"
    } else {
        "_update_bridge.exe"
    });

    let resp = ureq::get(download_url)
        .set("User-Agent", &format!("VietNQFileBridge/{}", config::APP_VERSION))
        .timeout(std::time::Duration::from_secs(120))
        .call();

    match resp {
        Ok(r) => {
            let mut bytes = Vec::new();
            if let Err(e) = r.into_reader().read_to_end(&mut bytes) {
                return json!({ "ok": false, "error": format!("Lỗi tải file cập nhật: {}", e) });
            }
            if bytes.len() < 10_000 {
                return json!({ "ok": false, "error": "File tải về không hợp lệ (quá nhỏ)." });
            }
            if let Err(e) = fs::write(&stage_file, &bytes) {
                return json!({ "ok": false, "error": format!("Không ghi được file tạm: {}", e) });
            }
        }
        Err(e) => return json!({ "ok": false, "error": format!("Lỗi tải từ GitHub: {}", e) }),
    }

    // PowerShell self-updater script: đợi exe thoát -> thay thế exe + extension (giữ nguyên config.ini) -> chạy lại!
    let ps_path = base.join("_apply_update.ps1");
    let cur_exe = std::env::current_exe().unwrap_or_else(|_| base.join("VietNQFileBridge.exe"));
    let script = if is_zip {
        format!(
            r#"Start-Sleep -Seconds 2
Stop-Process -Name 'VietNQFileBridge' -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600
$tmp = Join-Path '{}' '_update_extract'
if (Test-Path $tmp) {{ Remove-Item $tmp -Recurse -Force }}
Expand-Archive -Path '{}' -DestinationPath $tmp -Force
$exe = Get-ChildItem -Path $tmp -Filter 'VietNQFileBridge.exe' -Recurse | Select-Object -First 1
if ($exe) {{ Copy-Item $exe.FullName '{}' -Force }}
$ext = Get-ChildItem -Path $tmp -Filter 'VietNQ_Arito_Extension' -Directory -Recurse | Select-Object -First 1
if ($ext) {{
  $dstExt = Join-Path '{}' 'VietNQ_Arito_Extension'
  if (-not (Test-Path $dstExt)) {{ New-Item -ItemType Directory -Path $dstExt -Force | Out-Null }}
  Copy-Item ($ext.FullName + '\*') $dstExt -Recurse -Force
  $localExt = Join-Path $env:LOCALAPPDATA 'VietNQFileTool\VietNQ_Arito_Extension'
  if (Test-Path $localExt) {{ Copy-Item ($ext.FullName + '\*') $localExt -Recurse -Force }}
}}
Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item '{}' -Force -ErrorAction SilentlyContinue
Start-Process -FilePath '{}'
"#,
            base.display(),
            stage_file.display(),
            cur_exe.display(),
            base.display(),
            stage_file.display(),
            cur_exe.display()
        )
    } else {
        format!(
            r#"Start-Sleep -Seconds 2
Stop-Process -Name 'VietNQFileBridge' -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600
Move-Item -Path '{}' -Destination '{}' -Force
Start-Process -FilePath '{}'
"#,
            stage_file.display(),
            cur_exe.display(),
            cur_exe.display()
        )
    };

    if let Err(e) = fs::write(&ps_path, script.as_bytes()) {
        return json!({ "ok": false, "error": format!("Không tạo được script cập nhật: {}", e) });
    }

    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &ps_path.to_string_lossy(),
        ])
        .spawn();

    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(800));
        std::process::exit(0);
    });

    json!({
        "ok": true,
        "message": "Đã tải xong bản mới! VietNQFileBridge sẽ tự khởi động lại sau 2 giây (giữ nguyên config.ini)."
    })
}
