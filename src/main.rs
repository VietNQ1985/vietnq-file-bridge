#![windows_subsystem = "windows"]

mod config;
mod file_cache;
mod gemini;
mod ocr_opt;
mod pdf_sign;
mod pdf_tools;
mod sync;
mod tray;
mod updater;
mod win_fs;

use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

static EMBEDDED_UI_GZ: &[u8] = include_bytes!("../assets/viewer_v2.html.gz");
static EMBEDDED_XLSX_GZ: &[u8] = include_bytes!("../assets/xlsx.min.js.gz");
static EMBEDDED_FAVICON_PNG: &[u8] = include_bytes!("../extension/icon128.png");
static EMBEDDED_UI_HTML: OnceLock<Vec<u8>> = OnceLock::new();

fn get_ui_html() -> &'static [u8] {
    EMBEDDED_UI_HTML.get_or_init(|| {
        let mut dec = GzDecoder::new(EMBEDDED_UI_GZ);
        let mut out = Vec::with_capacity(900_000);
        let _ = dec.read_to_end(&mut out);
        out
    })
}

fn cors_headers() -> Vec<Header> {
    vec![
        Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap(),
        Header::from_bytes("Access-Control-Allow-Methods", "GET, POST, OPTIONS").unwrap(),
        Header::from_bytes("Access-Control-Allow-Headers", "Content-Type").unwrap(),
        Header::from_bytes("Access-Control-Allow-Private-Network", "true").unwrap(),
        Header::from_bytes(
            "Access-Control-Expose-Headers",
            "X-Resolved-Name, X-Resolved-Path, X-Cache-Hit",
        )
        .unwrap(),
        Header::from_bytes("Cache-Control", "no-store").unwrap(),
    ]
}

fn respond_json(req: Request, status: u16, data: Value) {
    let body = serde_json::to_vec(&data).unwrap_or_else(|_| b"{}".to_vec());
    let mut res = Response::from_data(body).with_status_code(StatusCode(status));
    res.add_header(Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap());
    for h in cors_headers() {
        res.add_header(h);
    }
    let _ = req.respond(res);
}

fn parse_query(url: &str) -> (String, HashMap<String, String>) {
    let mut map = HashMap::new();
    let (path_part, qs) = match url.split_once('?') {
        Some((p, q)) => (p, q),
        None => (url, ""),
    };
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let kd = urlencoding::decode(&k.replace('+', " ")).unwrap_or_default().into_owned();
            let vd = urlencoding::decode(&v.replace('+', " ")).unwrap_or_default().into_owned();
            map.insert(kd.to_ascii_lowercase(), vd);
        }
    }
    (path_part.trim_end_matches('/').to_ascii_lowercase(), map)
}

fn read_json_body(req: &mut Request) -> Value {
    let mut s = String::new();
    let _ = req.as_reader().read_to_string(&mut s);
    serde_json::from_str(&s).unwrap_or_else(|_| json!({}))
}

fn handle_list(req: Request, q: &HashMap<String, String>) {
    let mut tpl = q
        .get("templatefolder")
        .map(|s| s.trim().trim_matches('"').to_string())
        .unwrap_or_default();
    let code = q.get("code").map(|s| s.trim().to_string()).unwrap_or_default();
    let view_all = q.get("all").map(|s| s == "1").unwrap_or(false);

    if tpl.is_empty() {
        tpl = config::get_template_folder();
    } else {
        config::write_ini("TemplateFolder", &tpl);
    }

    if tpl.is_empty() || code.is_empty() {
        respond_json(req, 200, json!({ "ok": true, "mainFolder": "", "targetDir": "", "items": [] }));
        return;
    }

    let clean_tpl = tpl.trim_end_matches(&['\\', '/'][..]);
    let tpl_p = Path::new(clean_tpl);
    let sub_folder = tpl_p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let root_path = tpl_p.parent().and_then(|p| p.parent());

    let Some(root_dir) = root_path else {
        respond_json(
            req,
            200,
            json!({ "ok": false, "error": "Đường dẫn Folder mẫu không đúng cấu trúc (cần dạng Root\\MaMau\\SubFolder)." }),
        );
        return;
    };

    let main_folder = root_dir.join(&code);
    let target_dir = if view_all {
        main_folder.clone()
    } else {
        main_folder.join(&sub_folder)
    };

    if !target_dir.is_dir() {
        respond_json(
            req,
            200,
            json!({
                "ok": true,
                "notFound": true,
                "mainFolder": main_folder.to_string_lossy(),
                "targetDir": target_dir.to_string_lossy(),
                "items": []
            }),
        );
        return;
    }

    // Fast Win32 FindFirstFileExW + parallel rayon .lnk resolution!
    let items = win_fs::list_files_fast(&target_dir, view_all);

    // Background pre-fetch of resolved files from VPN into local SSD cache!
    let prefetch_paths: Vec<PathBuf> = items
        .iter()
        .map(|it| {
            if it.is_lnk && !it.resolved_path.is_empty() {
                PathBuf::from(&it.resolved_path)
            } else {
                PathBuf::from(&it.path)
            }
        })
        .filter(|p| p.is_file())
        .collect();
    file_cache::prefetch_async(prefetch_paths);

    respond_json(
        req,
        200,
        json!({
            "ok": true,
            "notFound": false,
            "mainFolder": main_folder.to_string_lossy(),
            "targetDir": target_dir.to_string_lossy(),
            "items": items
        }),
    );
}

fn handle_file(req: Request, q: &HashMap<String, String>) {
    let file_path = q.get("path").map(|s| s.trim().to_string()).unwrap_or_default();
    let resolve_lnk = q.get("resolvelnk").map(|s| s != "0").unwrap_or(true);

    if file_path.is_empty() || !Path::new(&file_path).is_file() {
        respond_json(req, 404, json!({ "ok": false, "error": format!("Không tìm thấy file: {}", file_path) }));
        return;
    }

    let actual_path = if resolve_lnk && file_path.to_ascii_lowercase().ends_with(".lnk") {
        let target = win_fs::resolve_lnk_target(Path::new(&file_path));
        if target.is_empty() {
            respond_json(req, 404, json!({ "ok": false, "error": "Không giải mã được đích của file shortcut .lnk." }));
            return;
        }
        if !Path::new(&target).is_file() {
            respond_json(
                req,
                404,
                json!({ "ok": false, "error": format!("File gốc của shortcut không tồn tại hoặc chưa mở được: {}", target) }),
            );
            return;
        }
        PathBuf::from(target)
    } else {
        PathBuf::from(&file_path)
    };

    // Serve from local SSD cache if cached (instant ~5ms vs VPN!)
    let (serve_path, cache_hit) = file_cache::get_or_cache(&actual_path);
    let Ok(bytes) = fs::read(&serve_path) else {
        respond_json(req, 500, json!({ "ok": false, "error": "Không đọc được nội dung file." }));
        return;
    };

    let ext = actual_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = gemini::mime_for_ext(&ext);
    let rname = actual_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut res = Response::from_data(bytes).with_status_code(StatusCode(200));
    res.add_header(Header::from_bytes("Content-Type", mime).unwrap());
    res.add_header(
        Header::from_bytes("X-Resolved-Name", urlencoding::encode(&rname).into_owned()).unwrap(),
    );
    res.add_header(
        Header::from_bytes(
            "X-Resolved-Path",
            urlencoding::encode(&actual_path.to_string_lossy()).into_owned(),
        )
        .unwrap(),
    );
    res.add_header(Header::from_bytes("X-Cache-Hit", if cache_hit { "1" } else { "0" }).unwrap());
    for h in cors_headers() {
        res.add_header(h);
    }
    let _ = req.respond(res);
}

fn copy_dir_recursive(src: &Path, dst: &Path, overwrite: bool, copied: &mut usize, skipped: &mut usize) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let entries = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("~$") {
            continue;
        }
        let target = dst.join(&name);
        if p.is_dir() {
            copy_dir_recursive(&p, &target, overwrite, copied, skipped)?;
        } else {
            if !overwrite && target.exists() {
                *skipped += 1;
            } else {
                fs::copy(&p, &target).map_err(|e| e.to_string())?;
                *copied += 1;
            }
        }
    }
    Ok(())
}

fn handle_tool(mut req: Request) {
    let body = read_json_body(&mut req);
    let tpl = body["templateFolder"].as_str().unwrap_or("").trim().trim_matches('"');
    let src_file = body["sourceFile"].as_str().unwrap_or("").trim().trim_matches('"');
    let src_folder = body["sourceFolder"].as_str().unwrap_or("").trim().trim_matches('"');
    let mode = body["mode"].as_str().unwrap_or("copy");
    let overwrite = body["overwrite"].as_bool().unwrap_or(false);
    let create_missing = body["createMissing"].as_bool().unwrap_or(false);
    let folders: Vec<String> = body["folders"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).collect())
        .unwrap_or_default();

    let clean_tpl = tpl.trim_end_matches(&['\\', '/'][..]);
    let tpl_p = Path::new(clean_tpl);
    let sub_folder = tpl_p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(root_dir) = tpl_p.parent().and_then(|p| p.parent()) else {
        respond_json(req, 200, json!({ "ok": false, "error": "Folder mẫu không đúng cấu trúc Root\\MaMau\\SubFolder." }));
        return;
    };

    let (mut success, mut error, mut skip) = (0usize, 0usize, 0usize);
    let mut logs: Vec<String> = Vec::new();

    for fn_code in folders {
        if fn_code.is_empty() {
            continue;
        }
        let main_dir = root_dir.join(&fn_code);
        let target_dir = main_dir.join(&sub_folder);
        if !target_dir.is_dir() {
            if create_missing && main_dir.is_dir() {
                if let Err(e) = fs::create_dir_all(&target_dir) {
                    error += 1;
                    logs.push(format!("[LỖI] {}: {}", target_dir.display(), e));
                    continue;
                }
            } else {
                error += 1;
                logs.push(format!("[LỖI] Không tồn tại thư mục đích: {}", target_dir.display()));
                continue;
            }
        }

        if mode == "shortcut" {
            let sf = Path::new(src_file);
            if src_file.is_empty() || !sf.is_file() {
                error += 1;
                logs.push(format!("[LỖI] {}: File nguồn không tồn tại.", fn_code));
                continue;
            }
            let lnk_path = target_dir.join(format!("{}.lnk", sf.file_name().unwrap().to_string_lossy()));
            if !overwrite && lnk_path.exists() {
                skip += 1;
                logs.push(format!("[SKIP] {} (đã tồn tại)", lnk_path.display()));
                continue;
            }
            match win_fs::create_lnk_shortcut(sf, &lnk_path) {
                Ok(()) => {
                    success += 1;
                    logs.push(format!("[OK] Tạo shortcut: {}", lnk_path.display()));
                }
                Err(e) => {
                    error += 1;
                    logs.push(format!("[LỖI] {}: {}", fn_code, e));
                }
            }
        } else {
            let mut did = false;
            if !src_file.is_empty() && Path::new(src_file).is_file() {
                did = true;
                let sf = Path::new(src_file);
                let dest = target_dir.join(sf.file_name().unwrap());
                if !overwrite && dest.exists() {
                    skip += 1;
                    logs.push(format!("[SKIP] {} (đã tồn tại)", dest.display()));
                } else {
                    match fs::copy(sf, &dest) {
                        Ok(_) => {
                            success += 1;
                            logs.push(format!("[OK] Copy: {}", dest.display()));
                        }
                        Err(e) => {
                            error += 1;
                            logs.push(format!("[LỖI] {}: {}", fn_code, e));
                        }
                    }
                }
            }
            if !src_folder.is_empty() && Path::new(src_folder).is_dir() {
                did = true;
                let sd = Path::new(src_folder.trim_end_matches(&['\\', '/'][..]));
                let dest_sub = target_dir.join(sd.file_name().unwrap());
                let (mut c, mut sk) = (0, 0);
                match copy_dir_recursive(sd, &dest_sub, overwrite, &mut c, &mut sk) {
                    Ok(()) => {
                        success += c;
                        skip += sk;
                        logs.push(format!("[OK] Copy folder: {} (copy {}, bỏ qua {})", dest_sub.display(), c, sk));
                    }
                    Err(e) => {
                        error += 1;
                        logs.push(format!("[LỖI] {}: {}", fn_code, e));
                    }
                }
            }
            if !did {
                error += 1;
                logs.push(format!("[LỖI] {}: Chưa chọn File nguồn hoặc Source Folder hợp lệ.", fn_code));
            }
        }
    }

    respond_json(req, 200, json!({ "ok": true, "success": success, "error": error, "skip": skip, "logs": logs }));
}

fn handle_request(mut req: Request) {
    if *req.method() == Method::Options {
        let mut res = Response::empty(StatusCode(204));
        for h in cors_headers() {
            res.add_header(h);
        }
        let _ = req.respond(res);
        return;
    }

    let (path, q) = parse_query(req.url());
    let method = req.method().clone();

    match (method.clone(), path.as_str()) {
        (Method::Get, "") | (Method::Get, "/index.html") => {
            let mut res = Response::from_data(get_ui_html()).with_status_code(StatusCode(200));
            res.add_header(Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap());
            for h in cors_headers() {
                res.add_header(h);
            }
            let _ = req.respond(res);
        }
        (Method::Get, "/api/ping") => {
            let gkey = config::read_ini("GeminiApiKey");
            let (fc_cnt, fc_mb) = file_cache::stats();
            let (oc_cnt, oc_kb) = gemini::ocr_cache_stats();
            respond_json(
                req,
                200,
                json!({
                    "ok": true,
                    "engine": "rust",
                    "version": config::APP_VERSION,
                    "copyright": config::APP_COPYRIGHT,
                    "templateFolder": config::get_template_folder(),
                    "templateFile": config::read_ini("TemplateFile"),
                    "hasGeminiKey": !gkey.trim().is_empty(),
                    "geminiKeyMask": config::mask_key(&gkey),
                    "geminiModel": config::get_gemini_model(),
                    "showAutoFill": config::get_show_autofill(),
                    "openMode": config::get_open_mode(),
                    "quickPrompts": config::get_quick_prompts(),
                    "githubRepo": config::get_github_repo(),
                    "autoStart": win_fs::is_autostart_enabled(),
                    "fileCacheCount": fc_cnt,
                    "fileCacheMB": fc_mb,
                    "ocrCacheCount": oc_cnt,
                    "ocrCacheKB": oc_kb,
                    "extDir": config::base_dir().join("VietNQ_Arito_Extension").to_string_lossy()
                }),
            );
        }
        (Method::Post, "/api/open-settings") => {
            respond_json(req, 200, json!({ "ok": true }));
            tray::open_settings_page();
        }
        (Method::Post, "/api/settings") => {
            let body = read_json_body(&mut req);
            if let Some(tpl) = body["templateFolder"].as_str() {
                config::write_ini("TemplateFolder", tpl.trim().trim_matches('"'));
            }
            if let Some(key) = body["apiKey"].as_str() {
                if !key.trim().is_empty() {
                    config::write_ini("GeminiApiKey", key.trim());
                    gemini::clear_model_cache();
                }
            }
            if body["clearKey"].as_bool().unwrap_or(false) {
                config::write_ini("GeminiApiKey", "");
                gemini::clear_model_cache();
            }
            if let Some(m) = body["model"].as_str() {
                if !m.trim().is_empty() {
                    config::write_ini("GeminiModel", m.trim());
                }
            }
            if let Some(sf) = body["showAutoFill"].as_bool() {
                config::write_ini("ShowAutoFill", if sf { "1" } else { "0" });
            }
            if let Some(om) = body["openMode"].as_str() {
                let clean = om.trim().to_ascii_lowercase();
                if matches!(clean.as_str(), "both" | "popup" | "monitor2") {
                    config::write_ini("OpenMode", &clean);
                }
            }
            if let Some(repo) = body["githubRepo"].as_str() {
                config::write_ini("GitHubRepo", repo.trim());
            }
            if let Some(auto) = body["autoStart"].as_bool() {
                win_fs::set_autostart(auto);
            }
            if let Some(prompts) = body["quickPrompts"].as_array() {
                for (i, p) in prompts.iter().take(3).enumerate() {
                    let idx = i + 1;
                    if let Some(lbl) = p["label"].as_str() {
                        config::write_ini(&format!("Prompt{}Label", idx), lbl.trim());
                    }
                    if let Some(txt) = p["prompt"].as_str() {
                        config::write_ini(&format!("Prompt{}Text", idx), &config::escape_ini_multiline(txt.trim()));
                    }
                }
            }
            if body["resetPrompts"].as_bool().unwrap_or(false) {
                for (i, p) in config::default_quick_prompts().iter().enumerate() {
                    let idx = i + 1;
                    config::write_ini(&format!("Prompt{}Label", idx), &p.label);
                    config::write_ini(&format!("Prompt{}Text", idx), &config::escape_ini_multiline(&p.prompt));
                }
            }
            if body["clearOcrCache"].as_bool().unwrap_or(false) {
                gemini::clear_all_ocr_cache();
            }
            if body["clearFileCache"].as_bool().unwrap_or(false) {
                file_cache::clear_all();
            }
            respond_json(req, 200, json!({ "ok": true, "quickPrompts": config::get_quick_prompts() }));
        }
        (Method::Post, "/api/open-browser-ext") => {
            let body = read_json_body(&mut req);
            let browser = body["browser"].as_str().unwrap_or("chrome");
            let ext_dir = config::base_dir().join("VietNQ_Arito_Extension");
            win_fs::copy_to_clipboard(&ext_dir.to_string_lossy());
            if browser == "folder" {
                let _ = win_fs::open_in_explorer(&ext_dir.to_string_lossy());
            } else if browser == "edge" {
                let _ = std::process::Command::new("msedge.exe").arg("edge://extensions").spawn();
            } else {
                let _ = std::process::Command::new("chrome.exe").arg("chrome://extensions").spawn();
            }
            respond_json(req, 200, json!({ "ok": true, "extDir": ext_dir.to_string_lossy() }));
        }
        (Method::Get, "/assets/xlsx.js") => {
            let mut resp = Response::from_data(EMBEDDED_XLSX_GZ.to_vec())
                .with_status_code(StatusCode(200));
            resp.add_header(Header::from_bytes(&b"Content-Type"[..], &b"application/javascript; charset=utf-8"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Content-Encoding"[..], &b"gzip"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"public, max-age=86400"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap());
            let _ = req.respond(resp);
        }
        (Method::Get, "/favicon.ico") => {
            // Wrap PNG inside a standard 22-byte Windows ICO header so Chrome popup windows render it crisply!
            let png = EMBEDDED_FAVICON_PNG;
            let mut ico = Vec::with_capacity(22 + png.len());
            ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]); // ICONDIR (1 image)
            ico.extend_from_slice(&[128, 128, 0, 0, 1, 0, 32, 0]); // ICONDIRENTRY 128x128 32bpp
            ico.extend_from_slice(&(png.len() as u32).to_le_bytes()); // bytes in res
            ico.extend_from_slice(&22u32.to_le_bytes()); // image offset
            ico.extend_from_slice(png);
            let mut resp = Response::from_data(ico).with_status_code(StatusCode(200));
            resp.add_header(Header::from_bytes(&b"Content-Type"[..], &b"image/x-icon"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-cache"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap());
            let _ = req.respond(resp);
        }
        (Method::Get, "/favicon.png") => {
            let mut resp = Response::from_data(EMBEDDED_FAVICON_PNG.to_vec())
                .with_status_code(StatusCode(200));
            resp.add_header(Header::from_bytes(&b"Content-Type"[..], &b"image/png"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-cache"[..]).unwrap());
            resp.add_header(Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap());
            let _ = req.respond(resp);
        }
        (Method::Get, "/api/list") => handle_list(req, &q),
        (Method::Get, "/api/file") => handle_file(req, &q),
        (Method::Post, "/api/open") => {
            let body = read_json_body(&mut req);
            let target = body["path"].as_str().unwrap_or("").trim();
            if target.is_empty() || !Path::new(target).exists() {
                respond_json(req, 404, json!({ "ok": false, "error": format!("Không tìm thấy file: {}", target) }));
                return;
            }
            let actual = win_fs::resolve_actual_path(target);
            let actual_str = actual.to_string_lossy().into_owned();
            win_fs::open_without_zone_warning(&actual_str);
            respond_json(req, 200, json!({ "ok": true, "opened": actual_str }));
        }
        (Method::Post, "/api/explorer") => {
            let body = read_json_body(&mut req);
            let target = body["path"].as_str().unwrap_or("").trim();
            match win_fs::open_in_explorer(target) {
                Ok(()) => respond_json(req, 200, json!({ "ok": true })),
                Err(e) => respond_json(req, 404, json!({ "ok": false, "error": e })),
            }
        }
        (Method::Get, "/api/browse-folder") => {
            let p = win_fs::browse_dialog(true);
            respond_json(req, 200, json!({ "ok": true, "path": p }));
        }
        (Method::Get, "/api/browse-file") | (Method::Get, "/api/pick-file") => {
            let p = win_fs::browse_dialog(false);
            respond_json(req, 200, json!({ "ok": true, "path": p }));
        }
        (Method::Post, "/api/tool") => handle_tool(req),
        (Method::Get, "/api/gemini/config") | (Method::Post, "/api/gemini/config") => {
            if method == Method::Post {
                let body = read_json_body(&mut req);
                if body["clearKey"].as_bool().unwrap_or(false) {
                    config::write_ini("GeminiApiKey", "");
                    gemini::clear_model_cache();
                } else if let Some(k) = body["apiKey"].as_str() {
                    if !k.trim().is_empty() {
                        config::write_ini("GeminiApiKey", k.trim());
                        gemini::clear_model_cache();
                    }
                }
                if let Some(m) = body["model"].as_str() {
                    if !m.trim().is_empty() {
                        config::write_ini("GeminiModel", m.trim());
                    }
                }
            }
            let k = config::read_ini("GeminiApiKey");
            respond_json(
                req,
                200,
                json!({
                    "ok": true,
                    "hasKey": !k.trim().is_empty(),
                    "keyMask": config::mask_key(&k),
                    "model": config::get_gemini_model()
                }),
            );
        }
        (Method::Get, "/api/gemini/models") => {
            let key = config::read_ini("GeminiApiKey");
            if key.trim().is_empty() {
                respond_json(req, 200, json!({ "ok": false, "needKey": true, "error": "Chưa cấu hình Gemini API Key." }));
                return;
            }
            let refresh = q.get("refresh").map(|s| s == "1").unwrap_or(false);
            match gemini::fetch_models(&key, refresh) {
                Ok((models, rec)) => respond_json(
                    req,
                    200,
                    json!({
                        "ok": true,
                        "recommended": rec,
                        "selected": config::get_gemini_model(),
                        "models": models
                    }),
                ),
                Err(e) => respond_json(req, 200, json!({ "ok": false, "error": e })),
            }
        }
        (Method::Post, "/api/gemini/ask") => {
            let body = read_json_body(&mut req);
            let res = gemini::handle_ask(&body);
            respond_json(req, 200, res);
        }
        (Method::Get, "/api/gemini/cache") | (Method::Post, "/api/gemini/cache") => {
            let fp = if method == Method::Post {
                read_json_body(&mut req)["path"].as_str().unwrap_or("").to_string()
            } else {
                q.get("path").cloned().unwrap_or_default()
            };
            let actual = win_fs::resolve_actual_path(&fp);
            let rname = actual
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(cp) = gemini::get_ocr_cache_path(&actual) {
                if method == Method::Post {
                    let _ = fs::remove_file(&cp);
                    respond_json(req, 200, json!({ "ok": true, "cached": false, "cleared": true, "resolvedName": rname }));
                    return;
                }
                if let Ok(m) = fs::metadata(&cp) {
                    let ts = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .and_then(|d| chrono::DateTime::from_timestamp(d.as_secs() as i64, 0))
                        .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_default();
                    respond_json(
                        req,
                        200,
                        json!({ "ok": true, "cached": true, "chars": m.len(), "updatedAt": ts, "resolvedName": rname }),
                    );
                    return;
                }
            }
            respond_json(req, 200, json!({ "ok": true, "cached": false, "resolvedName": rname }));
        }
        (Method::Post, "/api/gemini/extract-grid") => {
            let body = read_json_body(&mut req);
            let res = gemini::handle_extract_grid(&body);
            respond_json(req, 200, res);
        }
        (Method::Post, "/api/gemini/batch-audit") => {
            let body = read_json_body(&mut req);
            let res = gemini::handle_batch_audit(&body);
            respond_json(req, 200, res);
        }
        (Method::Post, "/api/gemini/compare-sample") => {
            let body = read_json_body(&mut req);
            let res = gemini::handle_compare_sample(&body);
            respond_json(req, 200, res);
        }
        (Method::Post, "/api/gemini/raw") => {
            let body = read_json_body(&mut req);
            let res = gemini::handle_raw_generate(&body);
            respond_json(req, 200, res);
        }
        (Method::Get, "/api/sync/state") => {
            let since = q.get("since").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            respond_json(req, 200, sync::get_state(since));
        }
        (Method::Post, "/api/sync/state") => {
            let body = read_json_body(&mut req);
            let seq = sync::set_state(body);
            respond_json(req, 200, json!({ "ok": true, "seq": seq }));
        }
        (Method::Post, "/api/pdf/merge") => {
            let body = read_json_body(&mut req);
            let files: Vec<String> = body["files"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let out_dir = body["outputDir"].as_str().unwrap_or("").trim();
            let out_name_raw = body["outputName"].as_str().unwrap_or("").trim();
            let mut out_name = if out_name_raw.is_empty() {
                format!("Merged_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S"))
            } else {
                out_name_raw.to_string()
            };
            if !out_name.to_ascii_lowercase().ends_with(".pdf") {
                out_name.push_str(".pdf");
            }
            let target_dir = if !out_dir.is_empty() {
                PathBuf::from(out_dir)
            } else if let Some(first) = files.first() {
                win_fs::resolve_actual_path(first)
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| PathBuf::from("."))
            } else {
                PathBuf::from(".")
            };
            let out_path = target_dir.join(&out_name);
            match pdf_tools::merge_pdf_files(&files, &out_path) {
                Ok((file_cnt, page_cnt)) => respond_json(
                    req,
                    200,
                    json!({
                        "ok": true,
                        "output": out_path.to_string_lossy(),
                        "fileCount": file_cnt,
                        "pageCount": page_cnt
                    }),
                ),
                Err(e) => respond_json(req, 200, json!({ "ok": false, "error": e })),
            }
        }
        (Method::Post, "/api/pdf/rename/scan") => {
            let body = read_json_body(&mut req);
            let folder = body["folder"].as_str().unwrap_or("");
            let profile = body["profile"].as_str().unwrap_or("standard");
            let template = body["template"].as_str().unwrap_or("");
            let remove_terms: Vec<String> = body["removeTerms"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let res = pdf_tools::scan_rename_folder(folder, profile, template, &remove_terms);
            respond_json(req, 200, res);
        }
        (Method::Post, "/api/pdf/rename/apply") => {
            let body = read_json_body(&mut req);
            let pairs: Vec<(String, String)> = body["items"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            let p = v["path"].as_str()?.trim().to_string();
                            let n = v["newName"].as_str()?.trim().to_string();
                            if p.is_empty() || n.is_empty() { None } else { Some((p, n)) }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let res = pdf_tools::apply_renames(&pairs);
            respond_json(req, 200, res);
        }
        (Method::Post, "/api/pdf/rename/undo") => {
            let res = pdf_tools::undo_last_renames();
            respond_json(req, 200, res);
        }
        (Method::Get, "/api/esign/certs") => {
            match pdf_sign::list_windows_pdf_signing_certificates() {
                Ok(certs) => respond_json(req, 200, json!({ "ok": true, "certs": certs })),
                Err(e) => respond_json(req, 200, json!({ "ok": false, "error": e.to_string(), "certs": [] })),
            }
        }
        (Method::Post, "/api/esign/create-cert") => {
            match pdf_sign::create_windows_pdf_signing_certificate() {
                Ok(cert) => respond_json(req, 200, json!({ "ok": true, "cert": cert })),
                Err(e) => respond_json(req, 200, json!({ "ok": false, "error": e.to_string() })),
            }
        }
        (Method::Post, "/api/esign/sign") => {
            let body = read_json_body(&mut req);
            let files: Vec<String> = body["files"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            if files.is_empty() {
                respond_json(req, 200, json!({ "ok": false, "error": "Chưa chọn file PDF nào để ký." }));
                return;
            }
            let output_dir = body["outputDir"].as_str().unwrap_or("").trim().to_string();
            let thumbprint = body["thumbprint"].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let suffix = body["suffix"].as_str().unwrap_or("_signed").trim();
            let overwrite = body["overwrite"].as_bool().unwrap_or(false);
            let appearance = match body["appearance"].as_str().unwrap_or("compactRight") {
                "detailedLeft" => pdf_sign::PdfSignatureAppearance::DetailedLeft,
                _ => pdf_sign::PdfSignatureAppearance::CompactRight,
            };
            let position = match body["position"].as_str().unwrap_or("bottomRight") {
                "topLeft" => Some(pdf_sign::PdfSignaturePosition::TopLeft),
                "topRight" => Some(pdf_sign::PdfSignaturePosition::TopRight),
                "bottomLeft" => Some(pdf_sign::PdfSignaturePosition::BottomLeft),
                "bottomRight" => Some(pdf_sign::PdfSignaturePosition::BottomRight),
                _ => Some(pdf_sign::PdfSignaturePosition::BottomRight),
            };

            let mut results = Vec::new();
            let mut ok_count = 0usize;
            let mut err_count = 0usize;

            for raw_path in &files {
                let actual = win_fs::resolve_actual_path(raw_path);
                if !actual.is_file() {
                    err_count += 1;
                    results.push(json!({ "source": raw_path, "ok": false, "error": "Không tìm thấy file nguồn." }));
                    continue;
                }
                let stem = actual.file_stem().and_then(|s| s.to_str()).unwrap_or("document");
                let out_name = if overwrite && output_dir.is_empty() && suffix.is_empty() {
                    format!("{}.pdf", stem)
                } else {
                    format!("{}{}.pdf", stem, if suffix.is_empty() { "_signed" } else { suffix })
                };
                let target_dir = if !output_dir.is_empty() {
                    PathBuf::from(&output_dir)
                } else {
                    actual.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
                };
                let out_path = target_dir.join(&out_name);
                match pdf_sign::sign_pdf_file(&actual, &out_path, thumbprint.as_deref(), appearance, position) {
                    Ok(()) => {
                        ok_count += 1;
                        results.push(json!({
                            "source": actual.to_string_lossy(),
                            "output": out_path.to_string_lossy(),
                            "ok": true
                        }));
                    }
                    Err(e) => {
                        err_count += 1;
                        results.push(json!({
                            "source": actual.to_string_lossy(),
                            "ok": false,
                            "error": e.to_string()
                        }));
                    }
                }
            }
            respond_json(
                req,
                200,
                json!({
                    "ok": ok_count > 0,
                    "okCount": ok_count,
                    "errCount": err_count,
                    "results": results
                }),
            );
        }
        (Method::Get, "/api/sync/m1a/state") => {
            let since = q.get("since").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            respond_json(req, 200, sync::m1a_get_state(since));
        }
        (Method::Post, "/api/sync/m1a/state") => {
            let body = read_json_body(&mut req);
            let seq = sync::m1a_set_state(body);
            respond_json(req, 200, json!({ "ok": true, "seq": seq }));
        }
        (Method::Post, "/api/sync/m1a/command") => {
            let body = read_json_body(&mut req);
            let cmd_seq = sync::m1a_push_command(body);
            respond_json(req, 200, json!({ "ok": true, "cmdSeq": cmd_seq }));
        }
        (Method::Get, "/api/sync/m1a/command") => {
            respond_json(req, 200, sync::m1a_take_command());
        }
        (Method::Post, "/api/sync/apply") => {
            let body = read_json_body(&mut req);
            let res = sync::submit_apply(body["updates"].clone());
            respond_json(req, 200, res);
        }
        (Method::Get, "/api/sync/pending-apply") => {
            respond_json(req, 200, sync::get_pending_apply());
        }
        (Method::Post, "/api/sync/apply-result") => {
            let body = read_json_body(&mut req);
            let req_id = body["reqId"].as_str().unwrap_or("").to_string();
            sync::complete_apply(&req_id, body);
            respond_json(req, 200, json!({ "ok": true }));
        }
        (Method::Get, "/api/update/check") => {
            respond_json(req, 200, updater::check_update());
        }
        (Method::Post, "/api/update/install") => {
            let body = read_json_body(&mut req);
            let url = body["downloadUrl"].as_str().unwrap_or("");
            respond_json(req, 200, updater::install_update(url));
        }
        _ => respond_json(req, 404, json!({ "ok": false, "error": "Not found" })),
    }
}

fn main() {
    let Some(_guard) = win_fs::acquire_single_instance("VietNQFileBridge_47892_SingleInstance") else {
        // Đã chạy rồi -> gửi tín hiệu mở trang Cấu hình rồi thoát êm
        let _ = ureq::post(&format!("http://127.0.0.1:{}/api/open-settings", config::PORT))
            .timeout(std::time::Duration::from_secs(2))
            .call();
        return;
    };

    let addr = format!("127.0.0.1:{}", config::PORT);
    let Ok(server) = Server::http(&addr) else {
        return;
    };

    // Multi-threaded HTTP worker loop
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            std::thread::spawn(move || handle_request(req));
        }
    });

    tray::run_tray_loop();
}
