use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::os::windows::process::CommandExt;
use std::process::Command;
use thiserror::Error;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Error)]
pub enum PackageHubError {
    #[error("Failed to parse apps.json: {0}")]
    Parse(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageManagerKind {
    Winget,
    Choco,
    Scoop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageActionKind {
    Install,
    Upgrade,
    Uninstall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub foss: bool,
    pub winget_id: Option<String>,
    pub choco_id: Option<String>,
    pub scoop_id: Option<String>,
    pub description_es: String,
    pub description_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPack {
    pub id: String,
    pub name_es: String,
    pub name_en: String,
    pub description_es: String,
    pub description_en: String,
    pub app_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppsManifest {
    pub version: String,
    pub packs: Vec<AppPack>,
    pub apps: Vec<AppEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManagersStatus {
    pub winget: bool,
    pub choco: bool,
    pub scoop: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppHubCatalog {
    pub managers: PackageManagersStatus,
    pub packs: Vec<AppPack>,
    pub apps: Vec<AppEntry>,
    pub installed_app_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageStepLog {
    pub app_id: String,
    pub command_line: String,
    pub success: bool,
    pub dry_run: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageExecutionResult {
    pub dry_run: bool,
    pub succeeded: usize,
    pub skipped_or_failed: usize,
    pub logs: Vec<PackageStepLog>,
}

pub const EMBEDDED_APPS_JSON: &str = include_str!("../../../manifests/apps.json");

pub fn load_embedded_apps_manifest() -> Result<AppsManifest, PackageHubError> {
    Ok(serde_json::from_str(EMBEDDED_APPS_JSON)?)
}

fn command_exists(bin: &str) -> bool {
    Command::new("where.exe")
        .arg(bin)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn detect_managers() -> PackageManagersStatus {
    PackageManagersStatus {
        winget: command_exists("winget"),
        choco: command_exists("choco"),
        scoop: command_exists("scoop"),
    }
}

pub fn detect_installed_winget_ids(manifest: &AppsManifest) -> Vec<String> {
    let out = match Command::new("winget")
        .args(["list", "--accept-source-agreements"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };

    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    manifest
        .apps
        .iter()
        .filter(|app| {
            app.winget_id
                .as_ref()
                .map(|wid| text.contains(&wid.to_ascii_lowercase()))
                .unwrap_or(false)
        })
        .map(|app| app.id.clone())
        .collect()
}

pub fn build_package_command(
    app: &AppEntry,
    manager: PackageManagerKind,
    action: PackageActionKind,
) -> Option<(String, Vec<String>)> {
    match manager {
        PackageManagerKind::Winget => {
            let pkg = app.winget_id.as_ref()?.clone();
            let args = match action {
                PackageActionKind::Install => vec![
                    "install".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--silent".into(),
                    "--accept-package-agreements".into(),
                    "--accept-source-agreements".into(),
                ],
                PackageActionKind::Upgrade => vec![
                    "upgrade".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--silent".into(),
                    "--accept-package-agreements".into(),
                    "--accept-source-agreements".into(),
                ],
                PackageActionKind::Uninstall => vec![
                    "uninstall".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--silent".into(),
                ],
            };
            Some(("winget".into(), args))
        }
        PackageManagerKind::Choco => {
            let pkg = app.choco_id.as_ref()?.clone();
            let sub = match action {
                PackageActionKind::Install => "install",
                PackageActionKind::Upgrade => "upgrade",
                PackageActionKind::Uninstall => "uninstall",
            };
            Some(("choco".into(), vec![sub.into(), pkg, "-y".into()]))
        }
        PackageManagerKind::Scoop => {
            let pkg = app.scoop_id.as_ref()?.clone();
            let sub = match action {
                PackageActionKind::Install => "install",
                PackageActionKind::Upgrade => "update",
                PackageActionKind::Uninstall => "uninstall",
            };
            Some(("scoop".into(), vec![sub.into(), pkg]))
        }
    }
}

pub fn execute_package_batch(
    app_ids: &[String],
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    manifest: &AppsManifest,
) -> PackageExecutionResult {
    let mut logs = Vec::new();
    let mut succeeded = 0usize;
    let mut skipped_or_failed = 0usize;

    let unique_ids: BTreeSet<&String> = app_ids.iter().collect();
    for id in unique_ids {
        let Some(app) = manifest.apps.iter().find(|a| a.id == *id) else {
            skipped_or_failed += 1;
            continue;
        };

        let Some((prog, args)) = build_package_command(app, manager, action) else {
            skipped_or_failed += 1;
            logs.push(PackageStepLog {
                app_id: app.id.clone(),
                command_line: format!("{:?} not mapped for {}", manager, app.name),
                success: false,
                dry_run,
                output: "No package ID for selected manager".to_string(),
            });
            continue;
        };

        let cmd_str = format!("{} {}", prog, args.join(" "));
        if dry_run {
            succeeded += 1;
            logs.push(PackageStepLog {
                app_id: app.id.clone(),
                command_line: format!("[DRY-RUN] {}", cmd_str),
                success: true,
                dry_run: true,
                output: "Simulated without modifying installed apps".to_string(),
            });
        } else {
            match Command::new(&prog)
                .args(&args)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                Ok(out) => {
                    let ok = out.status.success();
                    if ok {
                        succeeded += 1;
                    } else {
                        skipped_or_failed += 1;
                    }
                    let combined = format!(
                        "{}{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    logs.push(PackageStepLog {
                        app_id: app.id.clone(),
                        command_line: cmd_str,
                        success: ok,
                        dry_run: false,
                        output: combined.chars().take(400).collect(),
                    });
                }
                Err(e) => {
                    skipped_or_failed += 1;
                    logs.push(PackageStepLog {
                        app_id: app.id.clone(),
                        command_line: cmd_str,
                        success: false,
                        dry_run: false,
                        output: e.to_string(),
                    });
                }
            }
        }
    }

    PackageExecutionResult {
        dry_run,
        succeeded,
        skipped_or_failed,
        logs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_manifest_integrity_and_packs_valid() {
        let manifest = load_embedded_apps_manifest().expect("apps.json parses");
        assert!(manifest.apps.len() >= 30);
        assert_eq!(manifest.packs.len(), 5);

        let ids: BTreeSet<&str> = manifest.apps.iter().map(|a| a.id.as_str()).collect();
        for pack in &manifest.packs {
            assert!(!pack.app_ids.is_empty());
            for id in &pack.app_ids {
                assert!(ids.contains(id.as_str()), "Broken app id '{}' in pack '{}'", id, pack.id);
            }
        }
    }

    #[test]
    fn command_builder_and_dry_run_batch() {
        let manifest = load_embedded_apps_manifest().unwrap();
        let firefox = manifest.apps.iter().find(|a| a.id == "firefox").unwrap();

        let (prog, args) = build_package_command(firefox, PackageManagerKind::Winget, PackageActionKind::Install).unwrap();
        assert_eq!(prog, "winget");
        assert!(args.contains(&"Mozilla.Firefox".to_string()));
        assert!(args.contains(&"--silent".to_string()));

        let res = execute_package_batch(
            &["firefox".into(), "7zip".into()],
            PackageManagerKind::Scoop,
            PackageActionKind::Install,
            true,
            &manifest,
        );
        assert!(res.dry_run);
        assert_eq!(res.succeeded, 2);
        assert!(res.logs.iter().all(|l| l.command_line.starts_with("[DRY-RUN] scoop install")));
    }
}
