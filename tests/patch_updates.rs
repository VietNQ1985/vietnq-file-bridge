//! Isolated update transactions; no real application, browser or registry writes.
#[allow(dead_code)]
#[path = "../src/installer_core.rs"]
mod installer_core;
#[allow(dead_code)]
#[path = "../src/patch_update.rs"]
mod patch_update;
#[allow(dead_code)]
#[path = "../src/version_store.rs"]
mod version_store;
use patch_update::{Archive, Manifest, PatchFile};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use version_store::{Entry, LAUNCHER, MAIN, UPDATER};
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn write(root: &Path, name: &str, b: &[u8]) {
    let p = root.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b).unwrap();
}
struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    m: Manifest,
    archives: HashMap<String, Vec<u8>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
impl Fixture {
    fn new() -> Self {
        let dir =
            std::env::temp_dir().join(format!("tentamus-patch-test-{}", uuid::Uuid::new_v4()));
        let root = dir.join("Cài đặt có dấu");
        fs::create_dir_all(&root).unwrap();
        let ext = "Tentamus_Lab_Assistant_Extension/";
        let ext_manifest = |v: &str, key: bool| {
            serde_json::to_vec(&json!({"manifest_version":3,"name":"Tentamus Lab Assistant","version":v,"key":if key{json!("PRESERVED_KEY")}else{serde_json::Value::Null},"content_scripts":[{"matches":["https://*.arito.vn/*"],"js":["arito_hook.js","m1a_dkkn.js"]}]})).unwrap()
        };
        let mut files = vec![
            (MAIN.to_string(), b"new-core".to_vec()),
            (LAUNCHER.to_string(), b"same-launcher".to_vec()),
            (UPDATER.to_string(), b"new-updater".to_vec()),
            (format!("{ext}manifest.json"), ext_manifest("99.0.0", false)),
            (
                format!("{ext}update-state.json"),
                br#"{"ready":true,"version":"99.0.0"}"#.to_vec(),
            ),
            (format!("{ext}arito_hook.js"), b"new-hook".to_vec()),
            (format!("{ext}m1a_dkkn.js"), b"same-m1a".to_vec()),
            (
                "PDFRenamer/local-ocr/model.onnx".to_string(),
                vec![41; 2_000_000],
            ),
        ];
        for (name, b) in &files {
            write(&root, name, b);
        }
        write(&root, MAIN, b"old-core");
        write(&root, UPDATER, b"old-updater");
        write(
            &root,
            &format!("{ext}manifest.json"),
            &ext_manifest("4.20.19", true),
        );
        write(&root, &format!("{ext}arito_hook.js"), b"old-hook");
        write(&root, "config.ini", b"USER SETTINGS AND KEY");
        write(&root, "PDFRenamer/rules.json", b"CUSTOM RULES");
        let receipt = json!({"version":"4.20.19","installDirectory":root.to_string_lossy(),"files":files.iter().map(|f|f.0.clone()).chain(["PDFRenamer/rules.json".to_string()]).collect::<Vec<_>>(),"extensionTargets":[]});
        write(
            &root,
            "installed-files.json",
            &serde_json::to_vec(&receipt).unwrap(),
        );
        let repo = "test/repo";
        let mut archives = HashMap::new();
        let mut specs = vec![];
        let mut entries = vec![];
        for role in ["App", "Runtime"] {
            let name = format!("Tentamus_v99.0.0_{role}_Files.zip");
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for (path, b) in files
                .iter_mut()
                .filter(|(p, _)| p.starts_with("PDFRenamer/") == (role == "Runtime"))
            {
                zip.start_file(path.as_str(), zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(b).unwrap();
                entries.push(PatchFile {
                    entry: Entry {
                        path: path.clone(),
                        bytes: b.len() as u64,
                        sha256: hash(b),
                        install: true,
                    },
                    archive: name.clone(),
                });
            }
            let raw = zip.finish().unwrap().into_inner();
            specs.push(Archive {
                name: name.clone(),
                url: format!("https://github.com/{repo}/releases/download/v99.0.0/{name}"),
                bytes: raw.len() as u64,
                sha256: hash(&raw),
            });
            archives.insert(name, raw);
        }
        let m = Manifest {
            format: 1,
            version: "99.0.0".into(),
            repo: repo.into(),
            files: entries,
            archives: specs,
        };
        Manifest::parse(&serde_json::to_vec(&m).unwrap(), repo, "99.0.0").unwrap();
        Self {
            dir,
            root,
            m,
            archives,
        }
    }
    fn stage(&self, name: &str) -> PathBuf {
        let dst = self.dir.join(name);
        self.m
            .stage_with(&self.root, &dst, |a, p| {
                fs::write(p, &self.archives[&a.name])?;
                Ok(())
            })
            .unwrap();
        dst
    }
}
#[test]
#[ignore = "Requires local legacy fixture, its manifest and a freshly built offline patch"]
fn local_ocr_upgrade_and_missing_model_repair() {
    let input = |key| PathBuf::from(std::env::var_os(key).unwrap());
    let load = |path: &Path| {
        let raw = fs::read(path).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        Manifest::parse(&raw, "VietNQ1985/vietnq-file-bridge", json["version"].as_str().unwrap())
            .unwrap()
    };
    let previous = load(&input("TENTAMUS_OLD_MANIFEST"));
    let patch_path = input("TENTAMUS_LOCAL_MANIFEST");
    let patch = load(&patch_path);
    let legacy = input("TENTAMUS_OLD_FIXTURE");
    let f = Fixture::new();
    // Never use a supplied install folder or receipt as the transaction target.
    let root = f.dir.join("Thử nâng cấp");
    let mut names = Vec::new();
    for file in &previous.files {
        let e = &file.entry;
        let data = fs::read(legacy.join(&e.path)).unwrap();
        assert_eq!(hash(&data), e.sha256);
        write(&root, &e.path, &data);
        names.push(&e.path);
    }
    let receipt = json!({"version":previous.version, "installDirectory":root,
                         "files":names, "extensionTargets":[]});
    write(&root, "installed-files.json", &serde_json::to_vec(&receipt).unwrap());
    assert!(root.join("PDFRenamer/tesseract-ocr/libjbig-0.dll").exists());
    let model = "PDFRenamer/tesseract-ocr/tessdata/vie.traineddata";
    let stage = |folder: &str| {
        let dst = f.dir.join(folder);
        let plan = patch.stage_with(&root, &dst, |archive, to| {
            fs::copy(patch_path.parent().unwrap().join(&archive.name), to)?;
            Ok(())
        }).unwrap();
        println!("{} {}", folder, serde_json::to_string(&plan).unwrap());
        patch_update::verify_payload(&dst, &patch.version).unwrap();
        assert_eq!(plan.archives.len(), 1);
        installer_core::run_restore(&root, &dst).unwrap();
        assert!(!root.join("PDFRenamer/tesseract-ocr/libjbig-0.dll").exists());
        assert!(root.join("NOTICES/Rust-dependencies.txt").is_file());
        assert!(root.join(model).is_file());
        plan.archives[0].clone()
    };
    assert!(stage("upgrade").ends_with("_App_Files.zip"));
    fs::remove_file(root.join(model)).unwrap();
    assert!(stage("repair").ends_with("_Runtime_Files.zip"));
}

#[test]
fn patch_retires_old_ocr_dlls_by_receipt_and_rollback_can_restore_them() {
    let f = Fixture::new();
    let file = f.root.join("installed-files.json");
    let mut receipt = version_store::jsonfile(&file).unwrap();
    let dlls = [
        "PDFRenamer/tesseract-ocr/libjbig-0.dll",
        "PDFRenamer/tesseract-ocr/libtiff-6.dll",
        "PDFRenamer/tesseract-ocr/libglib-2.0-0.dll",
    ];
    for path in dlls {
        write(&f.root, path, b"old runtime");
        receipt["files"].as_array_mut().unwrap().push(json!(path));
    }
    fs::write(file, serde_json::to_vec(&receipt).unwrap()).unwrap();
    let custom = "PDFRenamer/tesseract-ocr/user.dll";
    write(&f.root, custom, b"keep");
    let before = version_store::save(&f.root, &f.root).unwrap();
    installer_core::run_restore(&f.root, &f.stage("clean")).unwrap();
    for path in dlls {
        assert!(!f.root.join(path).exists());
    }
    assert_eq!(fs::read(f.root.join(custom)).unwrap(), b"keep");
    let back = f.dir.join("revert");
    version_store::stage(&f.root, &before.id, &back).unwrap();
    installer_core::run_restore(&f.root, &back).unwrap();
    for path in dlls {
        assert_eq!(fs::read(f.root.join(path)).unwrap(), b"old runtime");
    }
}

#[test]
fn only_downloads_changed_app_archive_and_rollback_includes_models_and_updater() {
    let f = Fixture::new();
    let model = f.root.join("PDFRenamer/local-ocr/model.onnx");
    let stamp = fs::metadata(&model).unwrap().modified().unwrap();
    let p = f.m.plan(&f.root).unwrap();
    assert_eq!(p.archives.len(), 1);
    assert!(p.archives[0].contains("App"));
    assert!(p.reused_files >= 3);
    let before = version_store::save(&f.root, &f.root).unwrap();
    assert!(before.files.iter().any(|x| x.path == UPDATER));
    assert!(before.files.iter().any(|x| x.path.ends_with("model.onnx")));
    let payload = f.stage("payload");
    patch_update::verify_payload(&payload, "99.0.0").unwrap();
    installer_core::run_restore(&f.root, &payload).unwrap();
    assert_eq!(fs::read(f.root.join(MAIN)).unwrap(), b"new-core");
    assert_eq!(fs::read(f.root.join(UPDATER)).unwrap(), b"new-updater");
    assert_eq!(
        fs::metadata(&model).unwrap().modified().unwrap(),
        stamp,
        "Unchanged model must not be rewritten"
    );
    let manifest = version_store::jsonfile(
        &f.root
            .join("Tentamus_Lab_Assistant_Extension/manifest.json"),
    )
    .unwrap();
    assert_eq!(manifest["key"], "PRESERVED_KEY");
    let back = f.dir.join("rollback");
    version_store::stage(&f.root, &before.id, &back).unwrap();
    installer_core::run_restore(&f.root, &back).unwrap();
    assert_eq!(fs::read(f.root.join(MAIN)).unwrap(), b"old-core");
    assert_eq!(fs::read(f.root.join(UPDATER)).unwrap(), b"old-updater");
    assert_eq!(
        fs::read(f.root.join("config.ini")).unwrap(),
        b"USER SETTINGS AND KEY"
    );
    assert_eq!(
        fs::read(f.root.join("PDFRenamer/rules.json")).unwrap(),
        b"CUSTOM RULES"
    );
}
#[test]
fn changed_or_missing_model_downloads_runtime_and_tamper_never_applies() {
    let f = Fixture::new();
    fs::remove_file(f.root.join("PDFRenamer/local-ocr/model.onnx")).unwrap();
    assert_eq!(f.m.plan(&f.root).unwrap().archives.len(), 2);
    let snapshot = version_store::save(&f.root, &f.root).unwrap();
    assert!(
        !snapshot
            .files
            .iter()
            .any(|entry| entry.path.ends_with("model.onnx")),
        "A missing optional model must not block backup before repair"
    );
    let payload = f.stage("missing-model");
    patch_update::verify_payload(&payload, "99.0.0").unwrap();
    let bad = f.dir.join("bad");
    assert!(f
        .m
        .stage_with(&f.root, &bad, |_, p| {
            fs::write(p, b"corrupt")?;
            Ok(())
        })
        .is_err());
    assert_eq!(fs::read(f.root.join(MAIN)).unwrap(), b"old-core");
    fs::write(payload.join(MAIN), b"modified after stage").unwrap();
    assert!(patch_update::verify_payload(&payload, "99.0.0").is_err());
}
#[test]
fn rejects_unsafe_manifest_paths_foreign_urls_duplicates_and_missing_core() {
    let f = Fixture::new();
    let original = serde_json::to_value(&f.m).unwrap();
    for path in [
        "../config.ini",
        "config.ini",
        "PDFRenamer/rules.json",
        "Tentamus Lab Assistant.exe:stream",
        "NOTICES/../config.ini",
    ] {
        let mut m = original.clone();
        m["files"][0]["path"] = json!(path);
        assert!(Manifest::parse(&serde_json::to_vec(&m).unwrap(), "test/repo", "99.0.0").is_err());
    }
    let mut m = original.clone();
    m["archives"][0]["url"] = json!("https://other.invalid/files.zip");
    assert!(Manifest::parse(&serde_json::to_vec(&m).unwrap(), "test/repo", "99.0.0").is_err());
    let mut m = original.clone();
    m["files"].as_array_mut().unwrap().pop();
    m["files"][0]["path"] = json!("NOTICES/test.txt");
    assert!(Manifest::parse(&serde_json::to_vec(&m).unwrap(), "test/repo", "99.0.0").is_err());
    let mut m = original.clone();
    let duplicate = m["files"][0].clone();
    m["files"].as_array_mut().unwrap().push(duplicate);
    assert!(Manifest::parse(&serde_json::to_vec(&m).unwrap(), "test/repo", "99.0.0").is_err());
    assert!(Manifest::parse(
        &serde_json::to_vec(&original).unwrap(),
        "test/repo",
        "98.0.0"
    )
    .is_err());
}
#[test]
fn local_file_race_aborts_before_touching_program_and_locked_target_rolls_back() {
    let f = Fixture::new();
    let dst = f.dir.join("race");
    assert!(f
        .m
        .stage_with(&f.root, &dst, |a, p| {
            write(
                &f.root,
                "PDFRenamer/local-ocr/model.onnx",
                b"changed during download",
            );
            fs::write(p, &f.archives[&a.name])?;
            Ok(())
        })
        .is_err());
    assert_eq!(fs::read(f.root.join(MAIN)).unwrap(), b"old-core");
    let g = Fixture::new();
    let payload = g.stage("locked");
    use std::os::windows::fs::OpenOptionsExt;
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(g.root.join(UPDATER))
        .unwrap();
    assert!(installer_core::run_restore(&g.root, &payload).is_err());
    drop(lock);
    assert_eq!(fs::read(g.root.join(MAIN)).unwrap(), b"old-core");
    assert_eq!(fs::read(g.root.join(UPDATER)).unwrap(), b"old-updater");
    assert_eq!(
        version_store::jsonfile(&g.root.join("installed-files.json")).unwrap()["version"],
        "4.20.19"
    );
}

#[test]
fn download_budget_cannot_grow_after_review() {
    let f = Fixture::new();
    let id = f.m.plan(&f.root).unwrap().fingerprint().unwrap();
    write(
        &f.root,
        "PDFRenamer/local-ocr/model.onnx",
        b"changed after review",
    );
    let dst = f.dir.join("changed-budget");
    assert!(f
        .m
        .stage_with_review(&f.root, &dst, &id, |_, _| panic!(
            "No request may be sent before a new review"
        ))
        .is_err());
    assert!(!dst.exists());
    assert_eq!(fs::read(f.root.join(MAIN)).unwrap(), b"old-core");
}

#[test]
#[ignore = "Requires a published patch and an isolated old-install fixture"]
fn stage_real_release_download_without_touching_the_running_app() {
    let root = PathBuf::from(std::env::var("TENTAMUS_PATCH_LIVE_ROOT").unwrap());
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("patch-live-"));
    let raw = fs::read(std::env::var("TENTAMUS_PATCH_LIVE_MANIFEST").unwrap()).unwrap();
    let meta: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let m = Manifest::parse(
        &raw,
        "VietNQ1985/vietnq-file-bridge",
        meta["version"].as_str().unwrap(),
    )
    .unwrap();
    let before = version_store::hash_file(&root.join(MAIN)).unwrap();
    let plan = m.plan(&root).unwrap();
    assert_eq!(plan.archives.len(), 1);
    assert!(plan.archives[0].ends_with("_App_Files.zip"));
    let dst = root
        .parent()
        .unwrap()
        .join(format!("patch-http-staging-{}", uuid::Uuid::new_v4()));
    m.stage_reviewed(&root, &dst, &plan.fingerprint().unwrap())
        .unwrap();
    patch_update::verify_payload(&dst, &m.version).unwrap();
    assert_eq!(version_store::hash_file(&root.join(MAIN)).unwrap(), before);
    println!("{}", serde_json::to_string(&plan).unwrap());
    fs::remove_dir_all(dst).unwrap();
}
