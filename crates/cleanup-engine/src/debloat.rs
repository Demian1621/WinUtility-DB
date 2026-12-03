use crate::guardrails::{is_protected_appx, IMMUTABLE_APPX_BLACKLIST};
use crate::manifest::{load_embedded_cleanup_manifest, AppxI18nText};
use crate::scanner::{CleanupExecutionReport, CleanupExecutionStep};
use chrono::Utc;
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppxItemStatus {
    pub id: String,
    pub tier: u8,
    pub default_selected: bool,
    pub installed: bool,
    pub matched_packages: Vec<String>,
    pub blocked_reason: Option<String>,
    pub i18n: HashMap<String, AppxI18nText>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppxScanResult {
    pub items: Vec<AppxItemStatus>,
    pub ryzen_x3d_protection_active: bool,
    pub onedrive_has_local_files: bool,
    pub immutable_blacklist: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct InstalledPkgRecord {
    name: String,
}

pub fn has_local_onedrive_files() -> bool {
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    let onedrive = home.join("OneDrive");
    if !onedrive.exists() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(&onedrive) else {
        return false;
    };
    entries
        .flatten()
        .any(|e| !e.file_name().to_string_lossy().eq_ignore_ascii_case("desktop.ini"))
}

fn query_installed_appx_names() -> Vec<String> {
    let ps = r#"
$names = @()
try { $names += (Get-AppxPackage -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name) } catch {}
try { $names += (Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Select-Object -ExpandProperty DisplayName) } catch {}
$out = $names | Where-Object { $_ } | Sort-Object -Unique | ForEach-Object { [PSCustomObject]@{ name = [string]$_ } }
if (-not $out) { '[]'; exit 0 }
@($out) | ConvertTo-Json -Compress
"#;
    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() || raw == "[]" {
        return Vec::new();
    }
    if raw.starts_with('{') {
        serde_json::from_str::<InstalledPkgRecord>(&raw)
            .map(|r| vec![r.name])
            .unwrap_or_default()
    } else {
        serde_json::from_str::<Vec<InstalledPkgRecord>>(&raw)
            .map(|v| v.into_iter().map(|r| r.name).collect())
            .unwrap_or_default()
    }
}

fn appx_pattern_matches(pkg: &str, pat: &str) -> bool {
    let pkg_low = pkg.trim().to_ascii_lowercase();
    let pat_low = pat.trim().to_ascii_lowercase();
    if pat_low.is_empty() {
        return false;
    }
    pkg_low == pat_low
        || pkg_low.starts_with(&format!("{}.", pat_low))
        || pkg_low.starts_with(&pat_low)
}

pub fn scan_appx_catalog(system: &SystemProfile) -> Result<AppxScanResult, String> {
    let manifest = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    let installed_pkgs = query_installed_appx_names();
    let onedrive_files = has_local_onedrive_files();
    let ryzen_x3d = system.cpu.ryzen_x3d_protection_active;

    let mut items = Vec::new();
    for entry in manifest.appx_catalog {
        let mut matched = Vec::new();
        for pat in &entry.patterns {
            for pkg in &installed_pkgs {
                if appx_pattern_matches(pkg, pat) && !matched.contains(pkg) {
                    matched.push(pkg.clone());
                }
            }
        }

        let blocked_reason = if entry.onedrive_sync_guard && onedrive_files {
            Some("onedrive_local_files".to_string())
        } else if matched.iter().any(|m| is_protected_appx(m, ryzen_x3d)) {
            Some("immutable_blacklist".to_string())
        } else {
            None
        };

        let installed = if !matched.is_empty() {
            true
        } else if entry.patterns.is_empty() && !entry.policy_actions.is_empty() {
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            let all_applied = entry.policy_actions.iter().all(|pol| {
                hklm.open_subkey(&pol.path)
                    .and_then(|k| k.get_value::<u32, _>(&pol.name))
                    .map(|v| v == pol.dword)
                    .unwrap_or(false)
            });
            !all_applied
        } else {
            false
        };
        items.push(AppxItemStatus {
            id: entry.id,
            tier: entry.tier,
            default_selected: entry.default_selected,
            installed,
            matched_packages: matched,
            blocked_reason,
            i18n: entry.i18n,
        });
    }

    Ok(AppxScanResult {
        items,
        ryzen_x3d_protection_active: ryzen_x3d,
        onedrive_has_local_files: onedrive_files,
        immutable_blacklist: IMMUTABLE_APPX_BLACKLIST
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    })
}

pub fn remove_appx_packages(
    requested_ids: &[String],
    allow_onedrive_with_files: bool,
    dry_run: bool,
    system: &SystemProfile,
) -> Result<CleanupExecutionReport, String> {
    let manifest = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    let ryzen_x3d = system.cpu.ryzen_x3d_protection_active;
    let onedrive_files = has_local_onedrive_files();
    let prefix = if dry_run { "[DRY-RUN] " } else { "" };
    let mut steps = Vec::new();

    for req in requested_ids {
        // Guardrail: reject ANY direct or indirect attempt targeting immutable blacklist or GameBar on X3D
        if is_protected_appx(req, ryzen_x3d) {
            steps.push(CleanupExecutionStep {
                target_id: req.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: format!("BLOCKED by immutable AppX / Ryzen X3D guard: {}", req),
            });
            continue;
        }

        let Some(entry) = manifest.appx_catalog.iter().find(|c| &c.id == req) else {
            // Even if unknown external JSON ID/package pattern is supplied, enforce protection
            steps.push(CleanupExecutionStep {
                target_id: req.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: format!("Rejected unknown or unapproved AppX id: {}", req),
            });
            continue;
        };

        if entry.onedrive_sync_guard && onedrive_files && !allow_onedrive_with_files {
            steps.push(CleanupExecutionStep {
                target_id: entry.id.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: "Blocked: local synced files detected in %USERPROFILE%\\OneDrive".into(),
            });
            continue;
        }

        if entry
            .patterns
            .iter()
            .any(|p| is_protected_appx(p, ryzen_x3d))
        {
            steps.push(CleanupExecutionStep {
                target_id: entry.id.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: "Blocked by immutable AppX / Ryzen X3D guard".into(),
            });
            continue;
        }

        let mut logs = Vec::new();
        let mut ok = true;

        if !entry.patterns.is_empty() {
            if dry_run {
                logs.push(format!(
                    "{}Remove-AppxPackage + Remove-AppxProvisionedPackage for [{}]",
                    prefix,
                    entry.patterns.join(", ")
                ));
            } else {
                for pat in &entry.patterns {
                    let safe_pat = pat.replace('\'', "");
                    let ps = format!(
                        "Get-AppxPackage -Name '{}*' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue; \
                         Get-AppxPackage -Name '{}*' -AllUsers -ErrorAction SilentlyContinue | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue; \
                         Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Where-Object {{ $_.DisplayName -like '{}*' }} | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Out-Null",
                        safe_pat, safe_pat, safe_pat
                    );
                    match Command::new("powershell.exe")
                        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
                        .creation_flags(CREATE_NO_WINDOW)
                        .output()
                    {
                        Ok(out) => {
                            if !out.status.success() {
                                ok = false;
                            }
                            logs.push(format!(
                                "AppX '{}' -> exit {:?}",
                                safe_pat,
                                out.status.code()
                            ));
                        }
                        Err(e) => {
                            ok = false;
                            logs.push(format!("AppX '{}' error: {}", safe_pat, e));
                        }
                    }
                }
            }
        }

        for pol in &entry.policy_actions {
            if dry_run {
                logs.push(format!(
                    "{}SET HKLM\\{}\\{} = {}",
                    prefix, pol.path, pol.name, pol.dword
                ));
            } else {
                let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
                match hklm.create_subkey(&pol.path) {
                    Ok((key, _)) => {
                        if let Err(e) = key.set_value(&pol.name, &pol.dword) {
                            ok = false;
                            logs.push(format!("Policy error: {}", e));
                        } else {
                            logs.push(format!("SET HKLM\\{}\\{} = {}", pol.path, pol.name, pol.dword));
                        }
                    }
                    Err(e) => {
                        ok = false;
                        logs.push(format!("Policy subkey error: {}", e));
                    }
                }
            }
        }

        steps.push(CleanupExecutionStep {
            target_id: entry.id.clone(),
            dry_run,
            success: ok,
            bytes_freed: 0,
            files_deleted: 0,
            skipped_locked: 0,
            skipped_recent: 0,
            scheduled_reboot: 0,
            detail: logs.join(" | "),
        });
    }

    Ok(CleanupExecutionReport {
        dry_run,
        total_bytes_freed: 0,
        total_files_deleted: 0,
        total_skipped_locked: 0,
        total_scheduled_reboot: 0,
        executed_at: Utc::now().to_rfc3339(),
        steps,
    })
}

pub fn profile_preset_for(profile_id: &str) -> Option<(Vec<String>, Vec<String>, Vec<String>)> {
    let manifest = load_embedded_cleanup_manifest().ok()?;
    let p = manifest.profile_presets.get(profile_id)?;
    Some((
        p.target_ids.clone(),
        p.appx_ids.clone(),
        p.servicing_actions.clone(),
    ))
}
