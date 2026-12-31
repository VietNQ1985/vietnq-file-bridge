#[path = "coverage_pdf.rs"]
mod pdf;
use crate::{config, record_templates::column};
use anyhow::{ensure, Context, Result};
use calamine::{Data, Reader};
use serde_json::{json, Value as V};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
};
const ADMIN: &str = r"azuread\vietnguyenquoc";
const KEY: &str = "RecordLibraryRoot";
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn s<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("").trim()
}
fn eq(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim().to_lowercase() == b.trim().to_lowercase()
}
fn identity() -> Result<String> {
    let out = std::process::Command::new(
        PathBuf::from(std::env::var_os("SystemRoot").context("Windows")?)
            .join("System32/whoami.exe"),
    )
    .creation_flags(0x08000000)
    .output()?;
    ensure!(
        out.status.success(),
        "Không xác định được tài khoản Windows"
    );
    let u = String::from_utf8(out.stdout)?.trim().to_lowercase();
    ensure!(u.contains('\\'), "Thiếu tên miền");
    Ok(u)
}
fn read(p: &Path) -> Result<V> {
    Ok(serde_json::from_slice(&fs::read(p).with_context(
        || format!("Không đọc được {}", p.display()),
    )?)?)
}
fn write(p: &Path, v: &V) -> Result<()> {
    let tmp = p.with_extension(uuid::Uuid::new_v4().to_string());
    fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    fs::rename(tmp, p)?;
    Ok(())
}
fn validate(r: &V) -> Result<()> {
    for k in ["dept", "sheet", "sample", "param", "header", "result"] {
        ensure!(
            !s(r, k).is_empty() && s(r, k).len() < 200,
            "Thiếu hoặc sai trường {k}"
        )
    }
    let a = column(s(r, "sample"))?;
    let b = column(s(r, "result"))?;
    ensure!(
        a != b && r["row"].as_u64().is_some_and(|n| n > 0 && n < 100000),
        "Kiểm tra dòng tiêu đề và cột"
    );
    ensure!(s(r, "method").len() < 200, "Phương pháp quá dài");
    Ok(())
}
fn can(u: &str, roles: &V, d: &str) -> bool {
    u == ADMIN
        || roles
            .as_array()
            .into_iter()
            .flatten()
            .any(|x| eq(s(x, "dept"), d) && eq(s(x, "user"), u))
}
fn cache(root: &str) -> PathBuf {
    config::base_dir().join(format!(
        "coverage-{:x}.json",
        Sha256::digest(root.as_bytes())
    ))
}
fn library(b: &V, u: &str) -> Result<V> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let op = s(b, "op");
    let saved = config::read_ini(KEY);
    let root = if op == "connect" {
        s(b, "root")
    } else {
        saved.as_str()
    };
    let admin = u == ADMIN;
    if root.is_empty() && matches!(op, "sync" | "scan") {
        return Ok(json!({"user":u,"admin":admin,"root":"","rules":[],"roles":[]}));
    }
    ensure!(
        Path::new(root).is_absolute() && !root.contains(['\r', '\n']),
        "Chọn đường dẫn tuyệt đối đến thư viện"
    );
    let dir = Path::new(root).join("Tentamus_RecordLibrary");
    let rp = dir.join("roles.json");
    let pending = dir.join("pending");
    let published = dir.join("approved");
    if op == "connect" && admin && !dir.try_exists()? {
        ensure!(Path::new(root).is_dir(), "Thư mục gốc chưa tồn tại");
        fs::create_dir(&dir)?;
        fs::create_dir(&pending)?;
        fs::create_dir(&published)?;
        write(&rp, &json!([]))?;
    }
    let mut roles = read(&rp)?;
    if op == "roles" {
        ensure!(admin, "Chỉ quản trị viên");
        let mut list = vec![];
        for x in b["roles"].as_array().context("Sai danh sách")? {
            ensure!(
                !s(x, "dept").is_empty() && s(x, "user").contains('\\'),
                "Dùng Bộ phận | DOMAIN\\user"
            );
            list.push(json!({"dept":s(x,"dept"),"user":s(x,"user")}));
        }
        roles = json!(list);
        write(&rp, &roles)?;
    }
    if op == "submit" {
        let mut r = json!({"id":uuid::Uuid::new_v4().to_string(),"author":u,"time":chrono::Local::now().to_rfc3339(),"row":b["row"].as_u64()});
        for k in [
            "dept", "sheet", "sample", "param", "header", "result", "method",
        ] {
            r[k] = json!(s(b, k))
        }
        validate(&r)?;
        write(&pending.join(format!("{}.json", s(&r, "id"))), &r)?;
    }
    let mut rules = vec![];
    for entry in fs::read_dir(&pending)? {
        let p = entry?.path();
        if !p.extension().is_some_and(|x| x == "json") {
            continue;
        }
        let mut r = read(&p)?;
        validate(&r)?;
        ensure!(
            uuid::Uuid::parse_str(s(&r, "id"))?.to_string() == s(&r, "id")
                && p.file_stem().unwrap() == s(&r, "id"),
            "Sai mã mẫu thư viện"
        );
        let manage = can(u, &roles, s(&r, "dept"));
        let folder = published.join(format!(
            "{:x}",
            Sha256::digest(s(&r, "dept").to_lowercase())
        ));
        let dest = folder.join(p.file_name().unwrap());
        if op == "decision" && s(b, "id") == s(&r, "id") {
            ensure!(manage, "Không có quyền duyệt bộ phận này");
            fs::create_dir_all(&folder)?;
            let mut history = if dest.try_exists()? {
                read(&dest)?
            } else {
                json!([])
            };
            history.as_array_mut().context("Lỗi lịch sử")?.push(json!({"rule":r,"active":b["active"]==true,"by":u,"time":chrono::Local::now().to_rfc3339()}));
            write(&dest, &history)?;
        }
        if dest.try_exists()? {
            let h = read(&dest)?;
            let last = h
                .as_array()
                .and_then(|x| x.last())
                .context("Thiếu lịch sử")?;
            ensure!(last["rule"] == r, "Đề xuất đã bị thay đổi");
            r["status"] = json!(if last["active"] == true {
                "Đã duyệt"
            } else {
                "Đã ngưng"
            });
            r["by"] = last["by"].clone();
            r["date"] = last["time"].clone();
        } else {
            r["status"] = json!("Chờ duyệt")
        }
        r["manage"] = json!(manage);
        rules.push(r)
    }
    ensure!(published.is_dir(), "Thiếu thư mục approved");
    if op == "connect" {
        config::update_ini(&[(KEY.into(), root.into())]).map_err(anyhow::Error::msg)?
    }
    let mut v = json!({"root":root,"user":u,"admin":admin,"roles":roles,"rules":rules,"time":chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()});
    if write(&cache(root), &v).is_err() {
        v["warning"] = json!("Không lưu được bộ nhớ đệm")
    }
    Ok(v)
}
fn run(b: &V) -> Result<V> {
    let u = identity()?;
    let op = s(b, "op");
    ensure!(
        matches!(
            op,
            "connect" | "sync" | "scan" | "roles" | "submit" | "decision"
        ),
        "Lệnh không hợp lệ"
    );
    let mut v = match library(b, &u) {
        Ok(v) => v,
        Err(e) if matches!(op, "sync" | "scan") => {
            let root = config::read_ini(KEY);
            let mut v = read(&cache(&root)).unwrap_or(json!({"rules":[],"roles":[]}));
            v["root"] = json!(root);
            v["user"] = json!(u);
            v["admin"] = json!(u == ADMIN);
            v["warning"] = json!(format!("Ngoại tuyến · {e:#}. Chỉ tham khảo bản lưu."));
            v["offline"] = json!(true);
            v
        }
        Err(e) => return Err(e),
    };
    if op == "scan" {
        v["items"] = scan(b, &v)?;
    }
    Ok(v)
}
pub fn handle(b: &V) -> V {
    match run(b) {
        Ok(mut v) => {
            v["templateFolder"] = json!(config::get_template_folder());
            v["ok"] = json!(true);
            v
        }
        Err(e) => json!({"ok":false,"error":format!("{e:#}")}),
    }
}
fn collect(dir: &Path, files: &mut Vec<PathBuf>, depth: u8) -> Result<()> {
    ensure!(depth < 24, "Quá nhiều thư mục con");
    for entry in fs::read_dir(dir)? {
        let e = entry?;
        let t = e.file_type()?;
        let p = e.path();
        if t.is_symlink() {
            anyhow::bail!("Liên kết thư mục cần kiểm tra")
        }
        if t.is_dir() {
            collect(&p, files, depth + 1)?
        } else if !e.file_name().to_string_lossy().starts_with("~$") {
            files.push(p)
        }
    }
    Ok(())
}
fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
fn mark(x: &mut V, n: i32, p: &Path, reason: &str, value: &str) {
    if x["rank"].as_i64().unwrap_or(-1) >= n as i64 {
        return;
    }
    x["page"] = V::Null;
    x["rank"] = json!(n);
    x["path"] = json!(p);
    x["reason"] = json!(reason);
    x["value"] = json!(value);
    x["status"] = json!(["Chưa tìm thấy", "Không xác minh được", "Cần kiểm tra", "Đủ"][n as usize])
}
fn inspect(data: &calamine::Range<Data>, sheet: &str, x: &mut V, p: &Path, lib: &V) {
    let sample = s(x, "sample").to_owned();
    let param = s(x, "param").to_owned();
    let rules: Vec<_> = lib["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            s(r, "status") == "Đã duyệt"
                && eq(s(r, "dept"), s(x, "dept"))
                && eq(s(r, "sheet"), sheet)
                && eq(s(r, "param"), &param)
                && (s(r, "method").is_empty() || eq(s(r, "method"), s(x, "method")))
        })
        .collect();
    let mut hit = None;
    for (i, j, c) in data.used_cells() {
        if eq(&c.to_string(), &sample) {
            hit = Some((i, j));
            break;
        }
    }
    let Some((i, j)) = hit else { return };
    let (top, left) = data.start().unwrap_or_default();
    mark(
        x,
        2,
        p,
        &format!(
            "{sheet} · dòng {}, cột {} · cần xác nhận chỉ tiêu hoặc bố cục",
            top + i as u32 + 1,
            left + j as u32 + 1
        ),
        "",
    );
    let mut matches = vec![];
    for r in rules {
        if validate(r).is_err() {
            continue;
        }
        let a = column(s(r, "sample")).unwrap() - 1;
        let col = column(s(r, "result")).unwrap() - 1;
        let h = r["row"].as_u64().unwrap() as u32 - 1;
        if !data
            .get_value((h, col))
            .is_some_and(|v| eq(&v.to_string(), s(r, "header")))
        {
            continue;
        }
        for row in h.max(top) + 1..=data.end().unwrap().0 {
            if data
                .get_value((row, a))
                .is_some_and(|v| eq(&v.to_string(), &sample))
            {
                let cell = data.get_value((row, col));
                let val = match cell {
                    Some(Data::String(v)) => v.trim().to_owned(),
                    Some(Data::Float(v)) => v.to_string(),
                    Some(Data::Int(v)) => v.to_string(),
                    _ => String::new(),
                };
                matches.push((format!("{sheet}!{}{}", s(r, "result"), row + 1), val))
            }
        }
    }
    matches.sort();
    matches.dedup();
    if matches.len() == 1 {
        let (loc, v) = &matches[0];
        let ok = !matches!(
            v.to_lowercase().as_str(),
            "" | "-" | "--" | "n/a" | "na" | "pending" | "chưa có" | "…" | "..." | "null" | "_"
        ) && !v.starts_with(['#', '='])
            && lib["offline"] != true;
        if ok {
            mark(x, 3, p, loc, v)
        } else if x["rank"] != 3 {
            x["reason"] = json!(format!(
                "{loc} · kết quả trống, không hợp lệ hoặc ngoại tuyến"
            ));
            x["path"] = json!(p)
        }
    }
}
fn analyze(p: &Path, ids: &[usize], out: &mut [V], lib: &V) -> Result<()> {
    let mut book = calamine::open_workbook_auto(p)?;
    for name in book.sheet_names() {
        let data = book.worksheet_range(&name)?;
        for &id in ids {
            inspect(&data, &name, &mut out[id], p, lib)
        }
    }
    Ok(())
}

fn sample_folder(path: &Path, code: &str, template: bool, all: bool) -> Result<PathBuf> {
    if !template {
        return Ok(path.join(code));
    }
    let root = path
        .parent()
        .and_then(Path::parent)
        .context("Folder mẫu cần dạng Gốc\\Mã mẫu\\Bộ phận")?;
    let sample = root.join(code);
    if all {
        Ok(sample)
    } else {
        Ok(sample.join(path.file_name().context("Thiếu thư mục bộ phận")?))
    }
}
#[test]
fn configured_folder() {
    let path = Path::new(r"\\lab\share\2026\26-001\HL");
    assert_eq!(
        sample_folder(path, "26-002", true, false).unwrap(),
        Path::new(r"\\lab\share\2026\26-002\HL")
    );
    assert_eq!(
        sample_folder(path, "26-002", true, true).unwrap(),
        Path::new(r"\\lab\share\2026\26-002")
    );
    assert_eq!(
        sample_folder(Path::new(r"Z:\Samples"), "S1", false, false).unwrap(),
        Path::new(r"Z:\Samples\S1")
    );
}
fn scan(b: &V, lib: &V) -> Result<V> {
    let target = |a: &str| {
        sample_folder(
            Path::new(s(b, "folder")),
            a,
            b["template"] == true,
            b["all"] == true,
        )
    };

    let root = Path::new(s(b, "folder"));
    ensure!(root.is_absolute(), "Chọn thư mục chứa các thư mục mã mẫu");
    let mut out = b["rows"].as_array().context("Thiếu dữ liệu")?.clone();
    ensure!(
        !out.is_empty() && out.len() <= 5000,
        "Cần từ 1 đến 5000 dòng Arito"
    );
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (id, x) in out.iter_mut().enumerate() {
        let a = s(x, "sample").to_owned();
        ensure!(
            !a.is_empty() && !a.contains(['\\', '/', ':']) && !a.ends_with('.') && x.is_object(),
            "Mã mẫu không hợp lệ"
        );
        x["rank"] = V::Null;
        mark(x, 0, &target(&a)?, "Không tìm thấy mã mẫu trong hồ sơ", "");
        groups.entry(a).or_default().push(id)
    }
    let mut docs: HashMap<Vec<u8>, (PathBuf, Vec<usize>)> = HashMap::new();
    for (a, ids) in groups {
        let dir = target(&a)?;
        let mut files = vec![];
        if let Err(e) = collect(&dir, &mut files, 0) {
            for &i in &ids {
                mark(&mut out[i], 1, &dir, &e.to_string(), "")
            }
        }
        for path in files {
            let p = crate::win_fs::resolve_actual_path(&path.to_string_lossy());
            if b["excel"] != true && !matches!(ext(&p).as_str(), "pdf" | "lnk") {
                continue;
            }
            if !matches!(
                ext(&p).as_str(),
                "xls" | "xlsx" | "xlsb" | "xlsm" | "ods" | "pdf"
            ) {
                if !matches!(ext(&p).as_str(), "ini" | "db" | "tmp") {
                    for &i in &ids {
                        mark(
                            &mut out[i],
                            1,
                            &path,
                            "Shortcut lỗi hoặc định dạng chưa hỗ trợ",
                            "",
                        )
                    }
                }
                continue;
            }
            let hash = (|| -> Result<_> {
                let mut f = fs::File::open(&p)?;
                ensure!(f.metadata()?.len() < 100 * 1024 * 1024, "File trên 100 MB");
                let mut h = Sha256::new();
                std::io::copy(&mut f, &mut h)?;
                Ok(h.finalize().to_vec())
            })();
            match hash {
                Ok(h) => docs
                    .entry(h)
                    .or_insert((p, vec![]))
                    .1
                    .extend_from_slice(&ids),
                Err(e) => {
                    for &i in &ids {
                        mark(&mut out[i], 1, &path, &e.to_string(), "")
                    }
                }
            }
        }
    }
    for (_, (p, mut ids)) in docs {
        ids.sort_unstable();
        ids.dedup();
        let result = if ext(&p) == "pdf" {
            pdf::analyze_pdf(&p, &ids, &mut out, b["ai"] == true)
        } else {
            analyze(&p, &ids, &mut out, lib)
        };
        if let Err(e) = result {
            for i in ids {
                mark(&mut out[i], 1, &p, &e.to_string(), "")
            }
        }
    }
    Ok(json!(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped() {
        let roles = json!([{"user":"lab\\an","dept":"HL"}]);
        assert!(can("lab\\an", &roles, "hl"));
        assert!(!can("lab\\an", &roles, "VS"));
        assert!(can(ADMIN, &roles, "VS"));
    }
    #[test]
    fn matrix() {
        let mut t = calamine::Range::new((0, 0), (2, 2));
        for (a, b, c) in [
            (0, 1, "Ca"),
            (0, 2, "Fe"),
            (1, 0, "S1"),
            (2, 0, "S10"),
            (1, 1, "0"),
            (2, 2, "23"),
        ] {
            t.set_value((a, b), Data::String(c.into()))
        }
        for (sample, param, offline, rank) in [
            ("S1", "Ca", false, 3),
            ("S1", "Ca", true, 2),
            ("S1", "Fe", false, 2),
            ("S10", "Ca", false, 2),
            ("S10", "Fe", false, 3),
            ("S", "Ca", false, 0),
        ] {
            let mut x = json!({"sample":sample,"param":param,"dept":"HL","rank":0});
            let lib = json!({"offline":offline,"rules":[{"dept":"HL","sheet":"Result","row":1,"status":"Đã duyệt","header":param,"param":param,"sample":"A","result":if param=="Ca"{"B"}else{"C"}}]});
            inspect(&t, "Result", &mut x, Path::new("a.xlsx"), &lib);
            assert_eq!(x["rank"], rank);
        }
    }
}
