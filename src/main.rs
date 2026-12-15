#![windows_subsystem = "windows"]

mod config;
mod app_log;
mod storage;
mod portable_config;
mod ocr_provider;
mod desktop;
mod file_cache;
mod gemini;
mod gemini_jobs;
mod cancellable_http;
mod document_input;
mod standalone_ocr;
mod ocr_opt;
mod local_ocr;
mod handwritten_date;
mod micro_preference;
mod micro_regions;
mod micro_repair;
mod document_ocr;
mod checkbox_ocr;
mod pdf_sign;
mod pdf_tools;
mod pdf_renamer;
mod native_pdf;
mod rename_rules;
mod sync;
mod tray;
mod updater;
#[allow(dead_code)]
mod patch_update;
mod workspace;
mod explorer;
mod explorer_icons;
mod excel_export;
mod testing_records;
mod workbook_snapshot;
mod workbook_layout;
mod document_ai;
mod record_intelligence;
mod record_templates;
mod version_store;
mod win_fs;
mod rustyfiles;
mod scan_task;
mod scan_jobs;
mod folder_scan;
mod raw_observations;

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
    if data["ok"] == false || status >= 400 {
        let route = req.url().split('?').next().unwrap_or("");
        let error = if route.starts_with("/api/gemini/") || route.starts_with("/api/sync/") {
            "Gemini/Arito request failed; inspect the application message."
        } else { data["error"].as_str().unwrap_or("Request failed") };
        app_log::event("WARN", "api_failed", json!({"route":route,"httpStatus":status,"error":error}));
    }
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

fn respond_gemini_operation(mut req:Request,handler:fn(&Value)->Value) {
    let route=req.url().split('?').next().unwrap_or("").to_string();
    let started=std::time::Instant::now();
    let body=read_json_body(&mut req);
    let mut result=gemini_jobs::run(&body,handler);
    let elapsed=started.elapsed().as_millis();
    result["elapsedMs"]=json!(elapsed);
    app_log::event(if result["ok"]==true{"INFO"}else{"WARN"},if result["inputUnavailable"]==true{"gemini_input_rejected"}else{"gemini_request_finished"},json!({
        "route":route,"elapsedMs":elapsed,"ok":result["ok"],"source":result["inputSource"],"fromCache":result["fromCache"],"model":result["model"]
    }));
    respond_json(req,200,result);
}

fn read_json_body(req: &mut Request) -> Value {
    let mut s = String::new();
    let _ = req.as_reader().read_to_string(&mut s);
    serde_json::from_str(&s).unwrap_or_else(|_| json!({}))
}
fn read_config_body(req: &mut Request) -> Result<Value, String> {
    let mut bytes = Vec::new();
    req.as_reader().take(1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|_| "Không đọc được yêu cầu cấu hình.")?;
    if bytes.len() > 1024 * 1024 { return Err("Cấu hình quá lớn (tối đa 1 MB).".into()); }
    serde_json::from_slice(&bytes).map_err(|_| "JSON cấu hình không hợp lệ.".into())
}
fn local_settings_origin(headers: &[Header]) -> bool {
    if let Some(origin) = headers.iter().find(|h| h.field.equiv("Origin")) {
        return [format!("http://127.0.0.1:{}",config::PORT),format!("http://localhost:{}",config::PORT)].iter().any(|allowed| origin.value.as_str() == allowed);
    }
    headers.iter().find(|h| h.field.equiv("Sec-Fetch-Site")).is_none_or(|h| ["none","same-origin"].contains(&h.value.as_str()))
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

// This route must receive an explicit POST from this installed application's origin.
fn standalone_ocr_request_allowed(req: &Request) -> bool {
    let header = |name: &'static str| req.headers().iter()
        .find(|h| h.field.equiv(name)).map(|h| h.value.as_str()).unwrap_or("");
    let origin = header("Origin");
    let host = header("Host");
    let local_host = [format!("127.0.0.1:{}", config::PORT), format!("localhost:{}", config::PORT)];
    local_host.iter().any(|local| local.as_str() == host && origin == format!("http://{local}"))
        && local_settings_origin(req.headers())
        && header("Content-Type").eq_ignore_ascii_case("application/octet-stream")
}

fn handle_standalone_ocr(mut req: Request, q: &HashMap<String, String>) {
    let (status, data) = if !standalone_ocr_request_allowed(&req) {
        (403, json!({"ok":false,"error":"Chỉ dùng OCR từ giao diện Tentamus trên máy này."}))
    } else if req.body_length().is_some_and(|n| n > standalone_ocr::MAX_BYTES) {
        (413, json!({"ok":false,"error":"File vượt giới hạn 32 MiB."}))
    } else {
        let mut bytes = Vec::new();
        let read = req.as_reader().take((standalone_ocr::MAX_BYTES + 1) as u64).read_to_end(&mut bytes);
        if read.is_err() {
            (400, json!({"ok":false,"error":"Không đọc được file đã chọn."}))
        } else if bytes.len() > standalone_ocr::MAX_BYTES {
            (413, json!({"ok":false,"error":"File vượt giới hạn 32 MiB."}))
        } else {
            let ext = q.get("ext").map(String::as_str).unwrap_or("");
            let language = q.get("lang").map(String::as_str).unwrap_or("vie+eng");
            let force = q.get("force").is_some_and(|v| v == "1");
            let use_gemini = q.get("gemini").is_some_and(|v| v == "1");
            if q.get("output").is_some_and(|v| v == "pdf") {
                match standalone_ocr::process_layout(ext, language, force, &bytes) {
                    Ok(bytes) => {
                        let mut response = Response::from_data(bytes);
                        response.add_header(Header::from_bytes("Content-Type", "application/pdf").unwrap());
                        response.add_header(Header::from_bytes("Content-Disposition", "attachment").unwrap());
                        response.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
                        let _ = req.respond(response);
                        return;
                    }
                    Err(error) => (422, json!({"ok":false,"error":error})),
                }
            } else {
                match standalone_ocr::process(ext, language, force, use_gemini, &bytes) {
                    Ok(value) => (200, value),
                    Err(error) => (422, json!({"ok":false,"error":error})),
                }
            }
        }
    };
    // No CORS or application log on this route; never persist document text.
    respond_standalone_ocr_json(req, status, data);
}

fn respond_standalone_ocr_json(req: Request, status: u16, data: Value) {
    let mut response = Response::from_data(serde_json::to_vec(&data).unwrap_or_default())
        .with_status_code(StatusCode(status));
    response.add_header(Header::from_bytes("Content-Type","application/json; charset=utf-8").unwrap());
    response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());
    let _ = req.respond(response);
}

fn handle_standalone_pdf_result(mut req: Request, q: &HashMap<String, String>, save: bool) {
    let limit = standalone_ocr::MAX_LAYOUT_OUTPUT;
    let (status, data) = if !standalone_ocr_request_allowed(&req) {
        (403, json!({"ok":false,"error":"Chỉ dùng OCR từ giao diện Tentamus trên máy này."}))
    } else if req.body_length().is_some_and(|n| n > limit) {
        (413, json!({"ok":false,"error":"PDF kết quả vượt giới hạn 96 MiB."}))
    } else {
        let mut bytes = Vec::new();
        let read = req.as_reader().take((limit + 1) as u64).read_to_end(&mut bytes);
        if bytes.len() > limit {
            (413, json!({"ok":false,"error":"PDF kết quả vượt giới hạn 96 MiB."}))
        } else if read.is_err() || !bytes[..bytes.len().min(1024)].windows(5).any(|part| part == b"%PDF-") {
            (400, json!({"ok":false,"error":"Không đọc được dữ liệu PDF kết quả."}))
        } else if save {
            let name = standalone_ocr::suggested_pdf_name(q.get("stem").map(String::as_str).unwrap_or(""));
            match win_fs::save_ocr_pdf(name, bytes) {
                Ok(Some(path)) => (200, json!({"ok":true,"path":path})),
                Ok(None) => (200, json!({"ok":true,"cancelled":true})),
                Err(error) => (422, json!({"ok":false,"error":error})),
            }
        } else {
            let page = q.get("page").and_then(|p| p.parse::<usize>().ok()).unwrap_or(0).min(24);
            match standalone_ocr::preview_layout(&bytes, page) {
                Ok(rendered) => {
                    let mut response = Response::from_data(rendered.png);
                    response.add_header(Header::from_bytes("Content-Type", "image/png").unwrap());
                    response.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
                    response.add_header(Header::from_bytes("X-OCR-Page", rendered.page.to_string()).unwrap());
                    response.add_header(Header::from_bytes("X-OCR-Page-Count", rendered.count.to_string()).unwrap());
                    let _ = req.respond(response);
                    return;
                }
                Err(error) => (422, json!({"ok":false,"error":error})),
            }
        }
    };
    respond_standalone_ocr_json(req, status, data);
}

fn handle_request(mut req: Request) {
    if *req.method() == Method::Options {
        if matches!(parse_query(req.url()).0.as_str(), "/api/standalone-ocr" | "/api/standalone-ocr/preview" | "/api/standalone-ocr/save") {
            let _ = req.respond(Response::empty(StatusCode(403)));
            return;
        }
        let mut res = Response::empty(StatusCode(204));
        for h in cors_headers() {
            res.add_header(h);
        }
        let _ = req.respond(res);
        return;
    }

    let (path, q) = parse_query(req.url());
    let method = req.method().clone();
    if path.starts_with("/api/explorer/") && !local_settings_origin(req.headers()) {
        respond_json(req,403,json!({"ok":false,"error":"Mở Explorer từ giao diện Tentamus trên máy này."}));
        return;
    }
    if (path.starts_with("/api/config/") || path.starts_with("/api/diagnostics") || path.starts_with("/api/update/") || path.starts_with("/api/records/") || path.starts_with("/api/raw-obs/") || path == "/api/document-ai" || path == "/api/workspace" || (method == Method::Post && (path == "/api/settings" || path == "/api/gemini/config"))) && !local_settings_origin(req.headers()) {
        respond_json(req,403,json!({"ok":false,"error":"Mở chức năng cấu hình/chẩn đoán từ giao diện Tentamus trên máy này."}));
        return;
    }

    let _activity=if path.starts_with("/api/") && !path.starts_with("/api/update/") && !(method==Method::Get && (path=="/api/ping" || path.starts_with("/api/sync/"))) {
        let Some(guard)=updater::activity() else {respond_json(req,409,json!({"ok":false,"error":"Ứng dụng đang khởi động lại"}));return;};Some(guard)
    }else{None};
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
            let (pdf_oc_cnt,pdf_oc_kb)=pdf_renamer::cache_stats();
            let (rc_cnt, rc_mb) = testing_records::record_cache_stats();
            respond_json(
                req,
                200,
                json!({
                    "ok": true,
                    "engine": "rust",
                    "desktop": true,
                    "desktopEngine": "webview2",
                    "folderEngine": "rustyfiles",
                    "installDirectory": config::base_dir().to_string_lossy(),
                    "incrementalListing": true,
                    "explorer":true,
                    "localPreview":config::LOCAL_PREVIEW,
                    "pdfScanCancellation": true,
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
                    "pdfOcrCacheCount":pdf_oc_cnt,
                    "pdfOcrCacheKB":pdf_oc_kb,
                    "recordCacheCount": rc_cnt,
                    "recordCacheMB": rc_mb,
                    "extDir": config::base_dir().join("Tentamus_Lab_Assistant_Extension").to_string_lossy()
                }),
            );
        }
        (Method::Get, "/api/desktop/status") => {
            respond_json(req, 200, desktop::status());
        }
        (Method::Post, "/api/desktop/open") => {
            let body = read_json_body(&mut req);
            let result = desktop::View::parse(body["view"].as_str().unwrap_or("current")).and_then(desktop::open);
            respond_json(req, 200, match result { Ok(()) => json!({"ok":true,"engine":"webview2"}), Err(error) => json!({"ok":false,"error":error}) });
        }
        (Method::Post, "/api/open-settings") => {
            respond_json(req, 200, json!({ "ok": true }));
            tray::open_settings_page();
        }
        (Method::Post, "/api/settings") => {
            let result=read_config_body(&mut req).and_then(|body| portable_config::save_settings(&body));
            respond_json(req,200,result.unwrap_or_else(|error| json!({"ok":false,"error":error})));
        }
        (Method::Post, "/api/config/export") | (Method::Post, "/api/config/import/preview") | (Method::Post, "/api/config/import") => {
            let result=read_config_body(&mut req).and_then(|body| match path.as_str() {
                "/api/config/export"=>portable_config::export(&body),
                "/api/config/import/preview"=>portable_config::preview(&body),
                _=>portable_config::import(&body),
            });
            respond_json(req,200,result.unwrap_or_else(|error| json!({"ok":false,"error":error})));
        }
        (Method::Get, "/api/diagnostics") => {
            let mut report=app_log::report(q.get("limit").and_then(|s|s.parse().ok()).unwrap_or(200));
            report["geminiOcr"]=ocr_provider::health();
            report["desktop"]=app_log::sanitize(&desktop::status());
            respond_json(req,200,report);
        }
        (Method::Post, "/api/diagnostics/open") => {
            let result=win_fs::open_in_explorer(&app_log::directory().to_string_lossy());
            respond_json(req,200,result.map(|_|json!({"ok":true})).unwrap_or_else(|error|json!({"ok":false,"error":error})));
        }
        (Method::Post, "/api/open-browser-ext") => {
            let body = read_json_body(&mut req);
            let browser = body["browser"].as_str().unwrap_or("chrome");
            let ext_dir = config::base_dir().join("Tentamus_Lab_Assistant_Extension");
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
            let mut resp = Response::from_data(include_bytes!("../assets/tentamus.ico").to_vec()).with_status_code(StatusCode(200));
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
        (Method::Get, "/assets/explorer.js") | (Method::Get, "/assets/explorer.css") => {
            let css=path.ends_with(".css");
            let bytes=if css{include_bytes!("../assets/explorer.css").as_slice()}else{include_bytes!("../assets/explorer.js").as_slice()};
            // Editable UI files are confined to the isolated local trial build.
            // Normal release builds always serve their embedded assets.
            let bytes=if config::LOCAL_PREVIEW{fs::read(config::base_dir().join("assets").join(if css{"explorer.css"}else{"explorer.js"})).unwrap_or_else(|_|bytes.to_vec())}else{bytes.to_vec()};
            let mut response=Response::from_data(bytes);
            response.add_header(Header::from_bytes("Content-Type",if css{"text/css; charset=utf-8"}else{"application/javascript; charset=utf-8"}).unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/api/explorer/roots") => respond_json(req,200,explorer::roots()),
        (Method::Get, "/api/explorer/health") => respond_json(req,200,explorer::health()),
        (Method::Get, "/api/explorer/icon") => {
            match explorer_icons::png(q.get("ext").map(String::as_str).unwrap_or(""),q.get("folder").is_some_and(|s|s=="1")){
                Ok(bytes)=>{let mut response=Response::from_data(bytes);response.add_header(Header::from_bytes("Content-Type","image/png").unwrap());response.add_header(Header::from_bytes("Cache-Control","private, max-age=3600").unwrap());let _=req.respond(response);},
                Err(e)=>respond_json(req,404,json!({"ok":false,"error":e}))
            }
        }
        (Method::Get, "/api/explorer/preferences") => respond_json(req,200,explorer::user_preferences()),
        (Method::Post, "/api/explorer/preferences") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::preferences(&body));}
        (Method::Post, "/api/explorer/list") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::start(body));}
        (Method::Get, "/api/explorer/job") => respond_json(req,200,explorer::status(q.get("id").map(String::as_str).unwrap_or(""),q.get("cursor").and_then(|s|s.parse().ok()),q.get("operation").is_some_and(|s|s=="1"),q.get("counts").is_some_and(|s|s=="1"))),
        (Method::Post, "/api/explorer/counts") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::start_counts(body));}
        (Method::Post, "/api/explorer/cancel") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::cancel(&body));}
        (Method::Post, "/api/explorer/release") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::release(&body));}
        (Method::Post, "/api/explorer/operate") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::operation(body));}
        (Method::Get, "/api/explorer/clipboard") => respond_json(req,200,explorer::clipboard(None)),
        (Method::Post, "/api/explorer/clipboard") => {let body=read_json_body(&mut req);respond_json(req,200,explorer::clipboard(Some(&body)));}
        (Method::Post, "/api/list/start") => {let body=read_json_body(&mut req);respond_json(req,200,folder_scan::start(body));}
        (Method::Get, "/api/list/job") => respond_json(req,200,folder_scan::status(q.get("id").map(String::as_str).unwrap_or(""),q.get("cursor").and_then(|s|s.parse().ok()))),
        (Method::Post, "/api/list/cancel") => {let body=read_json_body(&mut req);respond_json(req,200,folder_scan::cancel(&body));}
        (Method::Get, "/assets/scan-client.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/scan_client.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/assets/status-bar.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/status_bar.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());
            for header in cors_headers(){response.add_header(header);}
            let _=req.respond(response);
        }
        (Method::Get, "/assets/gemini-client.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/gemini_client.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/assets/updates.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/updates.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/assets/preferences.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/preferences.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);
        }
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
        (Method::Get, "/api/pdf/rename/pick-files") | (Method::Get, "/api/pick-pdf-files") => {
            let start=std::time::Instant::now();
            let result=win_fs::browse_pdf_files();
            let elapsed=start.elapsed().as_millis();
            respond_json(req,200,match result {
                Ok(paths)=>json!({"ok":true,"cancelled":paths.is_empty(),"paths":paths,"pickerElapsedMs":elapsed}),
                Err(error)=>json!({"ok":false,"error":error,"pickerElapsedMs":elapsed}),
            });
        }
        (Method::Get, "/api/browse-file") | (Method::Get, "/api/pick-file") => {
            let p = win_fs::browse_dialog(false);
            respond_json(req, 200, json!({ "ok": true, "path": p }));
        }
        (Method::Post, "/api/tool") => handle_tool(req),
        (Method::Get, "/api/gemini/config") | (Method::Post, "/api/gemini/config") => {
            if method == Method::Post {
                if let Err(error)=read_config_body(&mut req).and_then(|body|portable_config::save_settings(&body)) {
                    respond_json(req,200,json!({"ok":false,"error":error}));return;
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
            respond_gemini_operation(req,gemini::handle_ask);
        }
        (Method::Post, "/api/gemini/input") => {
            let body = read_json_body(&mut req);
            respond_json(req, 200, gemini_jobs::preflight(&body,gemini::input_status));
        }
        (Method::Get, "/api/gemini/cache") | (Method::Post, "/api/gemini/cache") => {
            let fp = if method == Method::Post {
                read_json_body(&mut req)["path"].as_str().unwrap_or("").to_string()
            } else {
                q.get("path").cloned().unwrap_or_default()
            };
            let actual = win_fs::resolve_actual_path(&fp);
            if method==Method::Post { gemini::forget_snapshot(&fp); }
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
                if let Some(m) = fs::metadata(&cp).ok().filter(|_|gemini::has_text_cache(&cp)) {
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
            respond_gemini_operation(req,gemini::handle_extract_grid);
        }
        (Method::Post, "/api/gemini/batch-audit") => {
            respond_gemini_operation(req,gemini::handle_batch_audit);
        }
        (Method::Post, "/api/gemini/compare-sample") => {
            respond_gemini_operation(req,gemini::handle_compare_sample);
        }
        (Method::Post, "/api/gemini/cancel") => {
            let body=read_json_body(&mut req);respond_json(req,200,gemini_jobs::cancel(&body));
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
            let res = pdf_renamer::request(&body);
            respond_json(req, 200, res);
        }
        (Method::Get, "/api/pdf/rename/rules") => {
            respond_json(req, 200, pdf_renamer::request(&json!({"action": "rules"})));
        }
        (Method::Get, "/api/pdf/rename/ocr-status") => { respond_json(req,200,json!({"ok":true,"gemini":ocr_provider::health()})); }
        (Method::Post, "/api/pdf/rename/rules") => {
            let body = read_json_body(&mut req);
            respond_json(req, 200, pdf_renamer::request(&json!({"action": "saveRules", "rules": body["rules"]})));
        }
        (Method::Post, "/api/pdf/rename/rebuild") => {
            let mut body = read_json_body(&mut req);
            body["action"] = json!("rebuild");
            respond_json(req, 200, pdf_renamer::request(&body));
        }
        (Method::Post, "/api/pdf/rename/preview") => {
            let mut body = read_json_body(&mut req);
            body["action"] = json!("preview");
            respond_json(req, 200, pdf_renamer::request(&body));
        }
        (Method::Post, "/api/pdf/rename/start") => {
            let body = read_json_body(&mut req);
            respond_json(req, 200, pdf_renamer::start_scan(body));
        }
        (Method::Get, "/api/pdf/rename/job") => {
            respond_json(req, 200, pdf_renamer::scan_status_cursor(q.get("id").map(String::as_str).unwrap_or(""),q.get("cursor").and_then(|s|s.parse().ok())));
        }
        (Method::Post, "/api/pdf/rename/cancel") => {let body=read_json_body(&mut req);respond_json(req,200,pdf_renamer::cancel_scan(&body));}
        (Method::Get, "/api/pdf/rename/undo") => {
            respond_json(req, 200, pdf_tools::rename_undo_status());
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
            app_log::event("INFO","pdf_rename_applied",json!({"requested":pairs.len(),"renamed":res["renamed"],"errorCount":res["errors"].as_array().map_or(0,Vec::len)}));
            respond_json(req, 200, res);
        }
        (Method::Post, "/api/pdf/rename/undo") => {
            let res = pdf_tools::undo_last_renames();
            app_log::event("INFO","pdf_rename_undone",json!({"restored":res["restored"],"canUndo":res["canUndo"]}));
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
            let page_target = match body["pageMode"].as_str().unwrap_or("first") {
                "last" => pdf_sign::PdfSignaturePage::Last,
                "custom" => {
                    let n = body["pageNumber"].as_u64().unwrap_or(1).max(1) as u32;
                    pdf_sign::PdfSignaturePage::Number(n)
                }
                _ => pdf_sign::PdfSignaturePage::First,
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
                match pdf_sign::sign_pdf_file(&actual, &out_path, thumbprint.as_deref(), appearance, position, page_target) {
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
        (Method::Get, "/assets/records.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/records.js").to_vec());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            let _=req.respond(response);
        }
        (Method::Get, "/assets/micro-records.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/micro_records.js").to_vec());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            let _=req.respond(response);
        }
        (Method::Get, "/assets/records.css") => {
            let mut response=Response::from_data(include_bytes!("../assets/records.css").to_vec());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());
            response.add_header(Header::from_bytes("Content-Type","text/css; charset=utf-8").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/api/records/micro-preference") => respond_json(req,200,json!({"ok":true,"enabled":micro_preference::enabled()})),
        (Method::Post, "/api/records/micro-preference") => {
            let result=read_config_body(&mut req).and_then(|body|micro_preference::save(&body));
            respond_json(req,200,result.unwrap_or_else(|error|json!({"ok":false,"error":error})));
        }
        (Method::Get, "/api/records/templates") => respond_json(req,200,record_templates::get()),
        (Method::Post, "/api/records/templates") => {let result=read_config_body(&mut req).and_then(|body|record_templates::save(&body));respond_json(req,200,result.unwrap_or_else(|error|json!({"ok":false,"error":error})));}
        (Method::Get, "/assets/record-templates.js") => {let mut response=Response::from_data(include_bytes!("../assets/record_templates.js").to_vec());response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);}
        (Method::Get, "/api/records/pick-excel") => respond_json(req,200,json!({"ok":true,"paths":win_fs::browse_excel_files()})),
        (Method::Post, "/api/records/workbook") => {let body=read_json_body(&mut req);respond_json(req,200,testing_records::workbook(&body));}
        (Method::Post, "/api/records/start") => {let body=read_json_body(&mut req);respond_json(req,200,testing_records::start(body));}
        (Method::Get, "/api/records/job") => respond_json(req,200,testing_records::status(q.get("id").map(String::as_str).unwrap_or(""),q.get("cursor").and_then(|s|s.parse().ok()))),
        (Method::Post, "/api/records/cancel") => {let body=read_json_body(&mut req);respond_json(req,200,testing_records::cancel(&body));}
        (Method::Post, "/api/records/save") => {let body=read_json_body(&mut req);respond_json(req,200,testing_records::save(&body));}
        (Method::Get, "/assets/standalone-ocr.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/standalone_ocr.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());
            let _=req.respond(response);
        }
        (Method::Post, "/api/standalone-ocr") => handle_standalone_ocr(req, &q),
        (Method::Post, "/api/standalone-ocr/preview") => handle_standalone_pdf_result(req, &q, false),
        (Method::Post, "/api/standalone-ocr/save") => handle_standalone_pdf_result(req, &q, true),
        (Method::Get, "/assets/workspace.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/workspace.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control","no-store").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/assets/pdf-picker.js") => {
            let mut response=Response::from_data(include_bytes!("../assets/pdf_picker.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type","application/javascript; charset=utf-8").unwrap());let _=req.respond(response);
        }
        (Method::Get, "/api/document-ai") => respond_json(req,200,json!({"ok":true,"documentAi":document_ai::load()})),
        (Method::Post, "/api/document-ai") => {let result=read_config_body(&mut req).and_then(|body|document_ai::save(&body));respond_json(req,200,result.unwrap_or_else(|error|json!({"ok":false,"error":error})));}
        (Method::Get, "/api/workspace") => respond_json(req,200,json!({"ok":true,"workspace":workspace::load()})),
        (Method::Post, "/api/workspace") => {let result=read_config_body(&mut req).and_then(|body|workspace::save(&body));respond_json(req,200,result.unwrap_or_else(|error|json!({"ok":false,"error":error})));}
        (Method::Get, "/api/raw-obs/sources") => respond_json(req, 200, raw_observations::get_sources()),
        (Method::Post, "/api/raw-obs/sources") => {
            let result = read_config_body(&mut req).and_then(|body| raw_observations::save_sources(&body));
            respond_json(req, 200, result.unwrap_or_else(|error| json!({"ok":false,"error":error})));
        }
        (Method::Post, "/api/raw-obs/start") => {
            let body = read_json_body(&mut req);
            respond_json(req, 200, raw_observations::start(body));
        }
        (Method::Get, "/api/raw-obs/job") => respond_json(
            req,
            200,
            raw_observations::status(
                q.get("id").map(String::as_str).unwrap_or(""),
                q.get("cursor").and_then(|s| s.parse().ok()),
            ),
        ),
        (Method::Post, "/api/raw-obs/cancel") => {
            let body = read_json_body(&mut req);
            respond_json(req, 200, raw_observations::cancel(&body));
        }
        (Method::Post, "/api/raw-obs/hash") => {
            let body = read_json_body(&mut req);
            respond_json(req, 200, raw_observations::hash_files(&body));
        }
        (Method::Get, "/assets/raw-obs.js") => {
            let mut response = Response::from_data(include_bytes!("../assets/raw_obs.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type", "application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
            let _ = req.respond(response);
        }
        (Method::Get, "/assets/raw-obs.css") => {
            let mut response = Response::from_data(include_bytes!("../assets/raw_obs.css").to_vec());
            response.add_header(Header::from_bytes("Content-Type", "text/css; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
            let _ = req.respond(response);
        }
        (Method::Get, "/assets/help.js") => {
            let mut response = Response::from_data(include_bytes!("../assets/help.js").to_vec());
            response.add_header(Header::from_bytes("Content-Type", "application/javascript; charset=utf-8").unwrap());
            response.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
            let _ = req.respond(response);
        }
        (Method::Get, "/api/update/check") => respond_json(req,200,updater::check_update(q.get("refresh").is_some_and(|v|v=="1"))),
        (Method::Get, "/api/update/versions") => respond_json(req,200,updater::versions()),
        (Method::Post, "/api/update/save") => respond_json(req,200,updater::save()),
        (Method::Post, "/api/update/install" | "/api/update/rollback") => {
            let body=read_json_body(&mut req);let action=path.rsplit('/').next().unwrap_or("");respond_json(req,200,updater::change(action,&body));
        }
        _ => respond_json(req, 404, json!({ "ok": false, "error": "Not found" })),
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Some(index)=arguments.iter().position(|arg|arg=="--record-export-worker") {
        let result=arguments.get(index+1).ok_or_else(||anyhow::anyhow!("Thiếu kế hoạch xuất")).and_then(|p|excel_export::worker(Path::new(p)));
        std::process::exit(if result.is_ok(){0}else{1});
    }
    if arguments.iter().any(|argument|argument=="--version") {println!("{}",config::APP_VERSION);return;}
    let background = arguments.iter().any(|arg| arg == "--background");
    let requested_view = arguments.iter().find_map(|arg| arg.strip_prefix("--view=").or_else(|| arg.strip_prefix("--tab=")));
    let initial_view = requested_view.and_then(|view| desktop::View::parse(view).ok()).unwrap_or(desktop::View::Current);
    let Some(_guard) = win_fs::acquire_single_instance(&format!("VietNQFileBridge_{}_SingleInstance",config::PORT)) else {
        if !background {
            let view = requested_view.unwrap_or("current");
            let result = ureq::post(&format!("http://127.0.0.1:{}/api/desktop/open", config::PORT))
                .timeout(std::time::Duration::from_secs(3)).send_json(json!({"view":view}));
            if result.is_err() {
                let _ = ureq::post(&format!("http://127.0.0.1:{}/api/open-settings", config::PORT)).timeout(std::time::Duration::from_secs(2)).call();
            }
        }
        return;
    };

    let addr = format!("127.0.0.1:{}", config::PORT);
    app_log::init();
    let Ok(server) = Server::http(&addr) else {
        app_log::event("ERROR","server_bind_failed",json!({"port":config::PORT}));
        return;
    };

    // Prune expired Excel->PDF preview caches (> 7 days) cleanly in background at startup
    std::thread::spawn(|| testing_records::prune_old_record_cache(7));

    // Bounded 24-worker HTTP pool to avoid unbounded OS thread spawning from polling
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Request>(128);
        let shared_rx = std::sync::Arc::new(parking_lot::Mutex::new(rx));
        for _ in 0..24 {
            let worker_rx = shared_rx.clone();
            std::thread::spawn(move || loop {
                let req = {
                    let guard = worker_rx.lock();
                    guard.recv()
                };
                match req {
                    Ok(r) => handle_request(r),
                    Err(_) => break,
                }
            });
        }
        for req in server.incoming_requests() {
            if let Err(std::sync::mpsc::TrySendError::Full(returned)) = tx.try_send(req) {
                let _ = returned.respond(
                    Response::from_string("{\"ok\":false,\"error\":\"Bridge đang bận, thử lại sau.\"}")
                        .with_status_code(StatusCode(503)),
                );
            }
        }
    });

    tray::run_tray_loop(!background, initial_view);
}

#[cfg(test)] mod config_origin_tests {
    use super::*;
    #[test] fn secret_export_and_import_only_accept_the_local_application_origin() {
        let origin=|value:&str|vec![Header::from_bytes("Origin",value).unwrap()];
        assert!(local_settings_origin(&origin(&format!("http://127.0.0.1:{}",config::PORT))));
        assert!(local_settings_origin(&origin(&format!("http://localhost:{}",config::PORT))));
        assert!(local_settings_origin(&[]));
        for untrusted in ["https://evil.example","http://127.0.0.1:47892.evil.example","null","http://127.0.0.1:1234"] {assert!(!local_settings_origin(&origin(untrusted)));}
        assert!(!local_settings_origin(&[Header::from_bytes("Sec-Fetch-Site","cross-site").unwrap()]));
    }
}
