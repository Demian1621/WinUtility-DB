#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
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
    #[serde(default)]
    pub optimized: bool,
    #[serde(default)]
    pub replaces: Option<String>,
    #[serde(default)]
    pub ram_estimate: Option<String>,
    #[serde(default)]
    pub footprint: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub winget_id: Option<String>,
    pub choco_id: Option<String>,
    pub scoop_id: Option<String>,
    pub description_es: String,
    pub description_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPackTiers {
    pub lite: Vec<String>,
    pub base: Vec<String>,
    pub full: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPack {
    pub id: String,
    pub name_es: String,
    pub name_en: String,
    pub description_es: String,
    pub description_en: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub badge_es: Option<String>,
    #[serde(default)]
    pub badge_en: Option<String>,
    #[serde(default)]
    pub tiers: Option<AppPackTiers>,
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

/// Matches exact whitespace-delimited WinGet package IDs to avoid substring false positives
/// (e.g. `Mozilla.Firefox.ESR` must not match `Mozilla.Firefox`).
pub fn match_winget_list_output(stdout: &str, manifest: &AppsManifest) -> Vec<String> {
    let tokens: HashSet<String> = stdout
        .split_whitespace()
        .map(|tok| tok.to_ascii_lowercase())
        .collect();

    manifest
        .apps
        .iter()
        .filter(|app| {
            app.winget_id
                .as_ref()
                .map(|wid| tokens.contains(&wid.to_ascii_lowercase()))
                .unwrap_or(false)
        })
        .map(|app| app.id.clone())
        .collect()
}

pub fn detect_installed_winget_ids(manifest: &AppsManifest) -> Vec<String> {
    let out = match Command::new("winget")
        .args([
            "list",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };

    let text = String::from_utf8_lossy(&out.stdout);
    match_winget_list_output(&text, manifest)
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
                    "--disable-interactivity".into(),
                    "--accept-package-agreements".into(),
                    "--accept-source-agreements".into(),
                ],
                PackageActionKind::Upgrade => vec![
                    "upgrade".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--silent".into(),
                    "--disable-interactivity".into(),
                    "--accept-package-agreements".into(),
                    "--accept-source-agreements".into(),
                ],
                PackageActionKind::Uninstall => vec![
                    "uninstall".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--silent".into(),
                    "--disable-interactivity".into(),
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
        assert!(
            manifest.apps.len() >= 300,
            "Expected at least 300 apps, got {}",
            manifest.apps.len()
        );
        assert!(
            manifest.packs.len() >= 12,
            "Expected at least 12 packs, got {}",
            manifest.packs.len()
        );

        let valid_categories: BTreeSet<&str> = [
            "browsers",
            "communications",
            "development",
            "document",
            "games",
            "multimedia",
            "utilities",
            "drivers_hardware",
            "system_privacy",
            "runtimes_ms",
        ]
        .into_iter()
        .collect();

        let valid_footprints: BTreeSet<&str> =
            ["minimal", "low", "medium", "heavy"].into_iter().collect();

        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for app in &manifest.apps {
            assert!(
                ids.insert(app.id.as_str()),
                "Duplicate app id '{}'",
                app.id
            );
            assert!(
                valid_categories.contains(app.category.as_str()),
                "Invalid category '{}' for app '{}'",
                app.category,
                app.id
            );
            assert!(
                app.icon.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
                "Missing icon filename for app '{}'",
                app.id
            );
            assert!(
                app.ram_estimate
                    .as_deref()
                    .map(|s| !s.is_empty())
                    .unwrap_or(false),
                "Missing ram_estimate for app '{}'",
                app.id
            );
            assert!(
                app.footprint
                    .as_deref()
                    .map(|f| valid_footprints.contains(f))
                    .unwrap_or(false),
                "Invalid footprint for app '{}'",
                app.id
            );
            assert!(
                app.winget_id.is_some() || app.choco_id.is_some() || app.scoop_id.is_some(),
                "App '{}' has no package manager ID",
                app.id
            );
        }

        for pack in &manifest.packs {
            assert!(!pack.app_ids.is_empty());
            for id in &pack.app_ids {
                assert!(ids.contains(id.as_str()), "Broken app id '{}' in pack '{}'", id, pack.id);
            }
            let tiers = pack
                .tiers
                .as_ref()
                .unwrap_or_else(|| panic!("Pack '{}' missing tiers (lite/base/full)", pack.id));
            assert!(
                tiers.lite.len() < tiers.base.len() && tiers.base.len() < tiers.full.len(),
                "Pack '{}' tiers must satisfy lite < base < full ({} < {} < {})",
                pack.id,
                tiers.lite.len(),
                tiers.base.len(),
                tiers.full.len()
            );
            for (tier_name, tier_list) in [
                ("lite", &tiers.lite),
                ("base", &tiers.base),
                ("full", &tiers.full),
            ] {
                let mut seen_tier: BTreeSet<&str> = BTreeSet::new();
                for id in tier_list {
                    assert!(
                        ids.contains(id.as_str()),
                        "Broken app id '{}' in pack '{}' tier '{}'",
                        id,
                        pack.id,
                        tier_name
                    );
                    assert!(
                        seen_tier.insert(id.as_str()),
                        "Duplicate app id '{}' in pack '{}' tier '{}'",
                        id,
                        pack.id,
                        tier_name
                    );
                }
            }
        }

        for req_id in ["lol_las", "valorant_latam", "directx_runtime"] {
            let entry = manifest
                .apps
                .iter()
                .find(|a| a.id == req_id)
                .unwrap_or_else(|| panic!("Missing required app '{}'", req_id));
            assert!(
                entry.winget_id.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
                "App '{}' missing winget_id",
                req_id
            );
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
        assert!(args.contains(&"--disable-interactivity".to_string()));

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

    #[test]
    fn winget_exact_token_matching_avoids_substring_false_positives() {
        let manifest = load_embedded_apps_manifest().unwrap();
        let fake_stdout = "\
Name               Id                        Version   Source
--------------------------------------------------------------
Firefox ESR        Mozilla.Firefox.ESR       128.0     winget
GitHub Desktop     Git.GitHubDesktop         3.4.0     winget
";
        let matched = match_winget_list_output(fake_stdout, &manifest);
        assert!(
            !matched.contains(&"firefox".to_string()),
            "Substring false positive: Mozilla.Firefox.ESR matched firefox!"
        );
        assert!(
            !matched.contains(&"git".to_string()),
            "Substring false positive: Git.GitHubDesktop matched git!"
        );

        let exact_stdout = "Firefox   Mozilla.Firefox   130.0   winget\nGit   Git.Git   2.46.0   winget\n";
        let matched_exact = match_winget_list_output(exact_stdout, &manifest);
        assert!(matched_exact.contains(&"firefox".to_string()));
        assert!(matched_exact.contains(&"git".to_string()));
    }
}
