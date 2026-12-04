#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageProgressUpdate {
    pub index: usize,
    pub total: usize,
    pub app_id: String,
    pub app_name: String,
    pub phase: String,
    pub success: Option<bool>,
    pub detail: String,
    pub dry_run: bool,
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
                    "--source".into(),
                    "winget".into(),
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
                    "--source".into(),
                    "winget".into(),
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

#[cfg(windows)]
pub fn wait_for_msi_idle(max_wait: Duration) {
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        // SAFETY: Passing a static null-terminated UTF-16 mutex name; handle closed immediately if acquired.
        let res = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Global\\_MSIExecute")) };
        match res {
            Ok(handle) => {
                // SAFETY: Valid mutex handle returned by OpenMutexW.
                let _ = unsafe { CloseHandle(handle) };
                std::thread::sleep(Duration::from_millis(600));
            }
            Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                std::thread::sleep(Duration::from_millis(600));
            }
            Err(_) => return,
        }
    }
}

#[cfg(not(windows))]
pub fn wait_for_msi_idle(_max_wait: Duration) {}

pub fn classify_winget_exit(
    code: Option<i32>,
    action: PackageActionKind,
    combined_output: &str,
) -> (bool, bool, Option<&'static str>) {
    const UPDATE_NOT_APPLICABLE: i32 = 0x8A15_002Bu32 as i32; // -1978335189
    const NO_APPLICABLE_UPGRADE: i32 = 0x8A15_002Cu32 as i32; // -1978335188
    const PACKAGE_ALREADY_INSTALLED: i32 = 0x8A15_010Du32 as i32; // -1978334963
    const MSI_INSTALL_IN_PROGRESS: i32 = 1618;
    const MSI_INSTALL_IN_PROGRESS_HR: i32 = 0x8007_0652u32 as i32;
    const WINET_CANNOT_CONNECT: i32 = 0x8007_2EFDu32 as i32;
    const WINET_TIMEOUT: i32 = 0x8007_2EE2u32 as i32;
    const WINET_NAME_NOT_RESOLVED: i32 = 0x8007_2EE7u32 as i32;
    const HTTP_NOT_FOUND_404: i32 = 0x8019_0194u32 as i32;
    const WINGET_DOWNLOAD_HASH: i32 = 0x8A15_000Fu32 as i32;
    const WINGET_INSTALLER_HASH: i32 = 0x8A15_0041u32 as i32;

    if code == Some(0) {
        return (true, false, None);
    }

    if matches!(
        action,
        PackageActionKind::Install | PackageActionKind::Upgrade
    ) && matches!(
        code,
        Some(UPDATE_NOT_APPLICABLE | NO_APPLICABLE_UPGRADE | PACKAGE_ALREADY_INSTALLED)
    ) {
        return (true, false, Some("Already installed / up to date"));
    }

    let low = combined_output.to_ascii_lowercase();
    let is_msi_busy = matches!(
        code,
        Some(MSI_INSTALL_IN_PROGRESS | MSI_INSTALL_IN_PROGRESS_HR)
    ) || low.contains("1618")
        || low.contains("another installation is already in progress")
        || low.contains("ya hay otra instalación")
        || low.contains("ya hay otra instalacion");

    let is_transient_network_or_hash = matches!(
        code,
        Some(
            WINET_CANNOT_CONNECT
                | WINET_TIMEOUT
                | WINET_NAME_NOT_RESOLVED
                | HTTP_NOT_FOUND_404
                | WINGET_DOWNLOAD_HASH
                | WINGET_INSTALLER_HASH
        )
    ) || low.contains("0x8019")
        || low.contains("0x80072e")
        || low.contains("timed out")
        || low.contains("internet")
        || low.contains("download")
        || low.contains("hash");

    if is_msi_busy || is_transient_network_or_hash {
        return (false, true, Some("Transient MSI/download error"));
    }

    (false, false, None)
}

fn format_exit_note(code: Option<i32>, note: Option<&'static str>) -> String {
    match (code, note) {
        (Some(0), _) => String::new(),
        (Some(c), Some(n)) => format!("{} (0x{:08X})", n, c as u32),
        (Some(c), None) => format!("Exit code {} (0x{:08X})", c, c as u32),
        (None, Some(n)) => n.to_string(),
        (None, None) => "Terminated without exit code".to_string(),
    }
}

pub fn execute_package_batch(
    app_ids: &[String],
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    manifest: &AppsManifest,
) -> PackageExecutionResult {
    execute_package_batch_with_progress(app_ids, manager, action, dry_run, manifest, |_| {})
}

pub fn execute_package_batch_with_progress<F>(
    app_ids: &[String],
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    manifest: &AppsManifest,
    mut on_progress: F,
) -> PackageExecutionResult
where
    F: FnMut(PackageProgressUpdate),
{
    let mut logs = Vec::new();
    let mut succeeded = 0usize;
    let mut skipped_or_failed = 0usize;

    // Preserve user queue order while deduplicating IDs.
    let mut seen: HashSet<&str> = HashSet::new();
    let mut ordered_ids: Vec<&String> = Vec::new();
    for id in app_ids {
        if seen.insert(id.as_str()) {
            ordered_ids.push(id);
        }
    }

    let total = ordered_ids.len();
    for (idx, id) in ordered_ids.into_iter().enumerate() {
        let index = idx + 1;
        let Some(app) = manifest.apps.iter().find(|a| a.id == *id) else {
            skipped_or_failed += 1;
            let detail = format!("Unknown app id '{}'", id);
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: id.clone(),
                app_name: id.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        };

        on_progress(PackageProgressUpdate {
            index,
            total,
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Processing {} ({}/{})", app.name, index, total),
            dry_run,
        });

        let Some((prog, args)) = build_package_command(app, manager, action) else {
            skipped_or_failed += 1;
            let detail = "No package ID for selected manager".to_string();
            logs.push(PackageStepLog {
                app_id: app.id.clone(),
                command_line: format!("{:?} not mapped for {}", manager, app.name),
                success: false,
                dry_run,
                output: detail.clone(),
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        };

        let cmd_str = format!("{} {}", prog, args.join(" "));
        if dry_run {
            succeeded += 1;
            let output = "Simulated without modifying installed apps".to_string();
            logs.push(PackageStepLog {
                app_id: app.id.clone(),
                command_line: format!("[DRY-RUN] {}", cmd_str),
                success: true,
                dry_run: true,
                output: output.clone(),
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                phase: "done".into(),
                success: Some(true),
                detail: format!("[DRY-RUN] {} — {}", cmd_str, output),
                dry_run: true,
            });
            continue;
        }

        if matches!(manager, PackageManagerKind::Winget | PackageManagerKind::Choco) {
            wait_for_msi_idle(Duration::from_secs(25));
        }

        let max_attempts = 3usize;
        let mut final_ok = false;
        let mut final_output = String::new();

        for attempt in 1..=max_attempts {
            if attempt > 1 {
                on_progress(PackageProgressUpdate {
                    index,
                    total,
                    app_id: app.id.clone(),
                    app_name: app.name.clone(),
                    phase: "retrying".into(),
                    success: None,
                    detail: format!(
                        "Retrying {} (attempt {}/{}) after MSI/network pause...",
                        app.name, attempt, max_attempts
                    ),
                    dry_run: false,
                });
                if matches!(manager, PackageManagerKind::Winget | PackageManagerKind::Choco) {
                    wait_for_msi_idle(Duration::from_secs(20));
                }
                std::thread::sleep(Duration::from_secs(3));
            }

            match Command::new(&prog)
                .args(&args)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                Ok(out) => {
                    let combined = format!(
                        "{}{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    let code = out.status.code();
                    let (ok, should_retry, note) = if manager == PackageManagerKind::Winget {
                        classify_winget_exit(code, action, &combined)
                    } else {
                        (out.status.success(), false, None)
                    };

                    let exit_tag = format_exit_note(code, note);
                    let snippet: String = combined.trim().chars().take(360).collect();
                    final_output = match (exit_tag.is_empty(), snippet.is_empty()) {
                        (true, true) => String::new(),
                        (false, true) => exit_tag,
                        (true, false) => snippet,
                        (false, false) => format!("{} — {}", exit_tag, snippet),
                    };
                    final_ok = ok;

                    if ok || !should_retry || attempt == max_attempts {
                        break;
                    }
                }
                Err(e) => {
                    final_ok = false;
                    final_output = e.to_string();
                    break;
                }
            }
        }

        if final_ok {
            succeeded += 1;
        } else {
            skipped_or_failed += 1;
        }

        logs.push(PackageStepLog {
            app_id: app.id.clone(),
            command_line: cmd_str.clone(),
            success: final_ok,
            dry_run: false,
            output: final_output.clone(),
        });
        on_progress(PackageProgressUpdate {
            index,
            total,
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            phase: "done".into(),
            success: Some(final_ok),
            detail: if final_output.is_empty() {
                cmd_str
            } else {
                format!("{} — {}", cmd_str, final_output)
            },
            dry_run: false,
        });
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
    use std::collections::BTreeSet;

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
        assert!(args.contains(&"--source".to_string()));
        assert!(args.contains(&"winget".to_string()));
        assert!(args.contains(&"--silent".to_string()));
        assert!(args.contains(&"--disable-interactivity".to_string()));

        let (_, uninstall_args) =
            build_package_command(firefox, PackageManagerKind::Winget, PackageActionKind::Uninstall).unwrap();
        assert!(!uninstall_args.contains(&"--source".to_string()));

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
    fn winget_exit_classification_and_progress_order() {
        assert_eq!(
            classify_winget_exit(Some(0), PackageActionKind::Install, ""),
            (true, false, None)
        );
        assert_eq!(
            classify_winget_exit(Some(-1978334963), PackageActionKind::Install, ""),
            (true, false, Some("Already installed / up to date"))
        );
        assert_eq!(
            classify_winget_exit(Some(-1978335189), PackageActionKind::Upgrade, ""),
            (true, false, Some("Already installed / up to date"))
        );
        assert_eq!(
            classify_winget_exit(Some(1618), PackageActionKind::Install, "Error 1618"),
            (false, true, Some("Transient MSI/download error"))
        );
        assert_eq!(
            classify_winget_exit(Some(5), PackageActionKind::Install, "Access denied"),
            (false, false, None)
        );

        let manifest = load_embedded_apps_manifest().unwrap();
        let mut events = Vec::new();
        let res = execute_package_batch_with_progress(
            &["vlc".into(), "firefox".into(), "vlc".into()],
            PackageManagerKind::Winget,
            PackageActionKind::Install,
            true,
            &manifest,
            |ev| events.push(ev),
        );
        assert_eq!(res.succeeded, 2);
        assert_eq!(res.logs[0].app_id, "vlc");
        assert_eq!(res.logs[1].app_id, "firefox");
        assert_eq!(events.len(), 4);
        assert_eq!(events[0].phase, "starting");
        assert_eq!(events[0].index, 1);
        assert_eq!(events[0].total, 2);
        assert_eq!(events[1].phase, "done");
        assert_eq!(events[2].app_id, "firefox");
        assert_eq!(events[3].success, Some(true));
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
