#![allow(dead_code)]

mod installer_core;
mod version_store;

use anyhow::{bail, ensure, Context, Result};
use installer_core::InstallOptions;
use std::path::PathBuf;

fn take_value(args: &[String], i: &mut usize, flag: &str) -> Result<String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .with_context(|| format!("Thieu gia tri cho tham so {flag}"))
}

fn run(args: &[String]) -> Result<()> {
    let Some(cmd) = args.first().map(String::as_str) else {
        bail!("Thieu lenh thuc thi (install | uninstall | --version).");
    };
    match cmd {
        "--version" => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "install" => {
            let mut source_dir: Option<PathBuf> = None;
            let mut install_dir: Option<PathBuf> = None;
            let mut previous_dir: Option<PathBuf> = None;
            let mut log_path: Option<PathBuf> = None;
            let mut no_launch = false;
            let mut no_integration = false;
            let mut skip_webview2 = false;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--source" => source_dir = Some(PathBuf::from(take_value(args, &mut i, "--source")?)),
                    "--install-dir" => install_dir = Some(PathBuf::from(take_value(args, &mut i, "--install-dir")?)),
                    "--previous-dir" => {
                        let v = take_value(args, &mut i, "--previous-dir")?;
                        if !v.is_empty() {
                            previous_dir = Some(PathBuf::from(v));
                        }
                    }
                    "--log-path" => log_path = Some(PathBuf::from(take_value(args, &mut i, "--log-path")?)),
                    "--no-launch" => no_launch = true,
                    "--no-integration" => no_integration = true,
                    "--skip-webview2" => skip_webview2 = true,
                    unknown => bail!("Tham so khong hop le: {unknown}"),
                }
                i += 1;
            }

            let source_dir = source_dir.context("Thieu --source")?;
            let install_dir = install_dir
                .unwrap_or_else(|| PathBuf::from(r"C:\Tentamus Lab Assistant"));
            let log_path = log_path.unwrap_or_else(installer_core::default_log_path);

            installer_core::run_install(&InstallOptions {
                source_dir,
                install_dir,
                previous_dir,
                log_path,
                no_launch,
                no_integration,
                skip_webview2,
            })
        }
        "uninstall" => {
            let mut install_dir: Option<PathBuf> = None;
            let mut confirmed = false;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--install-dir" => install_dir = Some(PathBuf::from(take_value(args, &mut i, "--install-dir")?)),
                    "--confirmed" => confirmed = true,
                    unknown => bail!("Tham so khong hop le: {unknown}"),
                }
                i += 1;
            }

            ensure!(confirmed, "Thieu --confirmed cho lenh go cai dat.");
            let install_dir = install_dir.context("Thieu --install-dir")?;
            installer_core::run_uninstall(&install_dir)
        }
        other => bail!("Lenh khong hop le: {other}"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        eprintln!("{err:#}");
        std::process::exit(1);
    }
}
