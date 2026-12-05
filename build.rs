use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/tentamus.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numeric_version = format!("{},0", version.replace('.', ","));
    // Use the Windows SDK already required by the MSVC Rust build. No extra
    // resource compiler package or interpreter is needed on build/client PCs.
    let sdk = PathBuf::from(
        env::var_os("ProgramFiles(x86)").unwrap_or_else(|| "C:\\Program Files (x86)".into()),
    )
    .join("Windows Kits/10/bin");
    let arch = if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let mut compilers: Vec<_> = fs::read_dir(sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join(arch).join("rc.exe"))
        .filter(|path| path.is_file())
        .collect();
    compilers.sort();
    let rc = compilers.pop().unwrap_or_else(|| PathBuf::from("rc.exe"));
    for (bin, filename, description) in [
        (
            "tentamus-lab-assistant",
            "Tentamus Lab Assistant.exe",
            "Tentamus Lab Assistant",
        ),
        (
            "tentamus-lab-assistant-launcher",
            "Tentamus Lab Assistant Launcher.exe",
            "Tentamus Lab Assistant Desktop Launcher",
        ),
        ("tentamus-lab-assistant-updater","Tentamus Lab Assistant Updater.exe","Tentamus Lab Assistant Updater"),
    ] {
        let script = out.join(format!("{bin}.rc"));
        let resource = out.join(format!("{bin}.res"));
        let icon = root
            .join("assets/tentamus.ico")
            .to_string_lossy()
            .replace('\\', "/");
        fs::write(
            &script,
            format!(
                r#"
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric_version}
PRODUCTVERSION {numeric_version}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Tentamus Vietnam\0"
      VALUE "FileDescription", "{description}\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "Tentamus Lab Assistant\0"
      VALUE "OriginalFilename", "{filename}\0"
      VALUE "ProductName", "Tentamus Lab Assistant\0"
      VALUE "ProductVersion", "{version}\0"
      VALUE "LegalCopyright", "Copyright 2026 VietNQ - Tentamus Vietnam\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
            ),
        )
        .unwrap();
        let status = Command::new(&rc)
            .arg("/nologo")
            .arg("/c65001")
            .arg("/fo")
            .arg(&resource)
            .arg(&script)
            .status()
            .expect("Windows SDK rc.exe is required to embed the Tentamus logo");
        assert!(status.success(), "Windows resources could not be compiled");
        println!("cargo:rustc-link-arg-bin={bin}={}", resource.display());
    }
}
