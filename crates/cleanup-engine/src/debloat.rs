use crate::guardrails::{is_protected_appx, IMMUTABLE_APPX_BLACKLIST};
use crate::manifest::{load_embedded_cleanup_manifest, AppxI18nText};
use crate::scanner::{CleanupExecutionReport, CleanupExecutionStep};
use chrono::Utc;
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebloatProgress {
    pub index: usize,
    pub total: usize,
    pub item_id: String,
    pub phase: String,
    pub success: Option<bool>,
    pub detail: String,
    pub dry_run: bool,
}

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
    #[serde(default)]
    pub has_alternative_browser: bool,
    #[serde(default)]
    pub webview2_present: bool,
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

fn find_onedrive_setup_bins() -> Vec<PathBuf> {
    let mut setups = Vec::new();
    for raw in [
        r"C:\Windows\SysWOW64\OneDriveSetup.exe",
        r"C:\Windows\System32\OneDriveSetup.exe",
    ] {
        let p = PathBuf::from(raw);
        if p.exists() {
            setups.push(p);
        }
    }
    if let Some(local) = dirs::data_local_dir() {
        let base = local.join("Microsoft").join("OneDrive");
        if let Ok(entries) = std::fs::read_dir(&base) {
            for ent in entries.flatten() {
                let candidate = ent.path().join("OneDriveSetup.exe");
                if candidate.exists() && !setups.contains(&candidate) {
                    setups.push(candidate);
                }
            }
        }
    }
    setups
}

fn is_onedrive_win32_installed() -> bool {
    if let Some(local) = dirs::data_local_dir() {
        if local.join("Microsoft").join("OneDrive").join("OneDrive.exe").exists() {
            return true;
        }
    }
    for raw in [
        r"C:\Program Files\Microsoft OneDrive\OneDrive.exe",
        r"C:\Program Files (x86)\Microsoft OneDrive\OneDrive.exe",
    ] {
        if PathBuf::from(raw).exists() {
            return true;
        }
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OneDriveSetup.exe")
        .is_ok()
    {
        return true;
    }
    false
}

fn find_edge_setup_exe() -> Option<PathBuf> {
    // Strictly inspect Microsoft\Edge\Application — NEVER EdgeWebView!
    for base in [
        r"C:\Program Files (x86)\Microsoft\Edge\Application",
        r"C:\Program Files\Microsoft\Edge\Application",
    ] {
        let root = PathBuf::from(base);
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for ent in entries.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let setup = p.join("Installer").join("setup.exe");
                if setup.exists() {
                    return Some(setup);
                }
            }
        }
    }
    None
}

fn is_edge_browser_installed() -> bool {
    for raw in [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ] {
        if PathBuf::from(raw).exists() {
            return true;
        }
    }
    false
}

pub fn is_webview2_present() -> bool {
    let wv_dir = PathBuf::from(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application");
    if wv_dir.exists() {
        return true;
    }
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for sub in [
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    ] {
        if hklm
            .open_subkey(sub)
            .and_then(|k| k.get_value::<String, _>("pv"))
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
        {
            return true;
        }
    }
    hkcu.open_subkey(r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")
        .and_then(|k| k.get_value::<String, _>("pv"))
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

pub fn has_alternative_browser() -> bool {
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files\Mozilla Firefox\firefox.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Mozilla Firefox\firefox.exe"),
        PathBuf::from(r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"),
        PathBuf::from(r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe"),
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files\LibreWolf\librewolf.exe"),
        PathBuf::from(r"C:\Program Files\Zen Browser\zen.exe"),
        PathBuf::from(r"C:\Program Files\Waterfox\waterfox.exe"),
        PathBuf::from(r"C:\Program Files\Ablaze Floorp\floorp.exe"),
        PathBuf::from(r"C:\Program Files\Vivaldi\Application\vivaldi.exe"),
    ];
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
        candidates.push(local.join(r"Google\Chrome\Application\chrome.exe"));
        candidates.push(local.join(r"Programs\Opera\opera.exe"));
        candidates.push(local.join(r"Programs\Opera GX\opera.exe"));
        candidates.push(local.join(r"Vivaldi\Application\vivaldi.exe"));
        candidates.push(local.join(r"Thorium\Application\thorium.exe"));
        candidates.push(local.join(r"Zen Browser\zen.exe"));
    }
    candidates.into_iter().any(|p| p.exists())
}

pub fn scan_appx_catalog(system: &SystemProfile) -> Result<AppxScanResult, String> {
    let manifest = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    let installed_pkgs = query_installed_appx_names();
    let onedrive_files = has_local_onedrive_files();
    let ryzen_x3d = system.cpu.ryzen_x3d_protection_active;
    let webview2_ok = is_webview2_present();
    let alt_browser = has_alternative_browser();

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

        if entry.special_removal.as_deref() == Some("onedrive_win32") && is_onedrive_win32_installed() {
            matched.push("OneDriveSetup.exe (Win32)".to_string());
        } else if entry.special_removal.as_deref() == Some("edge_browser_keep_webview2")
            && is_edge_browser_installed()
        {
            matched.push("Microsoft Edge Browser (WebView2 protected)".to_string());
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
        } else if entry.patterns.is_empty()
            && entry.special_removal.is_none()
            && !entry.policy_actions.is_empty()
        {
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
        has_alternative_browser: alt_browser,
        webview2_present: webview2_ok,
    })
}

fn execute_onedrive_win32_removal(dry_run: bool, logs: &mut Vec<String>) -> bool {
    if dry_run {
        logs.push(
            "[DRY-RUN] taskkill /f /im OneDrive.exe | OneDriveSetup.exe /uninstall | Remove Explorer pin & Run key (preserves %USERPROFILE%\\OneDrive files)"
                .into(),
        );
        return true;
    }

    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", "OneDrive.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let setups = find_onedrive_setup_bins();
    if setups.is_empty() {
        logs.push("OneDriveSetup.exe not found; applying Explorer unpin and sync policies.".into());
    } else {
        for bin in setups {
            match Command::new(&bin)
                .arg("/uninstall")
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                Ok(out) => logs.push(format!(
                    "{} /uninstall -> exit {:?}",
                    bin.display(),
                    out.status.code()
                )),
                Err(e) => logs.push(format!("{} /uninstall error: {}", bin.display(), e)),
            }
        }
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run_key) = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        winreg::enums::KEY_SET_VALUE,
    ) {
        let _ = run_key.delete_value("OneDrive");
    }
    for clsid in [
        r"Software\Classes\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}",
        r"Software\Classes\Wow6432Node\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}",
    ] {
        if let Ok((k, _)) = hkcu.create_subkey(clsid) {
            let _ = k.set_value("System.IsPinnedToNameSpaceTree", &0u32);
        }
    }
    logs.push("Unpinned OneDrive from Explorer navigation pane and cleared Run autostart (user files untouched).".into());
    true
}

fn execute_edge_browser_removal_keep_webview2(dry_run: bool, logs: &mut Vec<String>) -> bool {
    if dry_run {
        logs.push(
            "[DRY-RUN] Edge setup.exe --uninstall --system-level --verbose-logging --force-uninstall | DoNotUpdateToEdgeWithChromium=1 | WebView2 Runtime preserved intact"
                .into(),
        );
        return true;
    }

    let mut ok = true;
    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", "msedge.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Some(setup_exe) = find_edge_setup_exe() {
        match Command::new(&setup_exe)
            .args([
                "--uninstall",
                "--system-level",
                "--verbose-logging",
                "--force-uninstall",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) => {
                logs.push(format!(
                    "{} --uninstall --system-level --force-uninstall -> exit {:?}",
                    setup_exe.display(),
                    out.status.code()
                ));
            }
            Err(e) => {
                ok = false;
                logs.push(format!("Edge setup.exe uninstall error: {}", e));
            }
        }
    } else {
        logs.push("Edge Win32 setup.exe not present under Microsoft\\Edge\\Application.".into());
    }

    // Exact Stable package removal only — NEVER wildcard that could affect WebView2.
    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-AppxPackage -Name 'Microsoft.MicrosoftEdge.Stable' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    match hklm.create_subkey(r"SOFTWARE\Microsoft\EdgeUpdate") {
        Ok((key, _)) => {
            if let Err(e) = key.set_value("DoNotUpdateToEdgeWithChromium", &1u32) {
                ok = false;
                logs.push(format!("EdgeUpdate policy error: {}", e));
            } else {
                logs.push("SET HKLM\\SOFTWARE\\Microsoft\\EdgeUpdate\\DoNotUpdateToEdgeWithChromium = 1".into());
            }
        }
        Err(e) => {
            ok = false;
            logs.push(format!("EdgeUpdate key error (Admin required): {}", e));
        }
    }

    if is_webview2_present() {
        logs.push("Verified: Microsoft Edge WebView2 Runtime preserved intact.".into());
    }
    ok
}

pub fn remove_appx_packages(
    requested_ids: &[String],
    allow_onedrive_with_files: bool,
    dry_run: bool,
    system: &SystemProfile,
) -> Result<CleanupExecutionReport, String> {
    remove_appx_packages_with_progress(
        requested_ids,
        allow_onedrive_with_files,
        dry_run,
        system,
        |_| {},
    )
}

pub fn remove_appx_packages_with_progress<F>(
    requested_ids: &[String],
    allow_onedrive_with_files: bool,
    dry_run: bool,
    system: &SystemProfile,
    mut on_progress: F,
) -> Result<CleanupExecutionReport, String>
where
    F: FnMut(DebloatProgress),
{
    let manifest = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    let ryzen_x3d = system.cpu.ryzen_x3d_protection_active;
    let onedrive_files = has_local_onedrive_files();
    let prefix = if dry_run { "[DRY-RUN] " } else { "" };
    let mut steps = Vec::new();
    let total = requested_ids.len();

    for (idx, req) in requested_ids.iter().enumerate() {
        let index = idx + 1;
        on_progress(DebloatProgress {
            index,
            total,
            item_id: req.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Processing {} ({}/{})", req, index, total),
            dry_run,
        });

        // Guardrail: reject ANY direct or indirect attempt targeting immutable blacklist or GameBar on X3D
        if is_protected_appx(req, ryzen_x3d) {
            let detail = format!("BLOCKED by immutable AppX / Ryzen X3D guard: {}", req);
            steps.push(CleanupExecutionStep {
                target_id: req.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: detail.clone(),
            });
            on_progress(DebloatProgress {
                index,
                total,
                item_id: req.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        }

        let Some(entry) = manifest.appx_catalog.iter().find(|c| &c.id == req) else {
            let detail = format!("Rejected unknown or unapproved AppX id: {}", req);
            steps.push(CleanupExecutionStep {
                target_id: req.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: detail.clone(),
            });
            on_progress(DebloatProgress {
                index,
                total,
                item_id: req.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        };

        if entry.onedrive_sync_guard && onedrive_files && !allow_onedrive_with_files {
            let detail =
                "Blocked: local synced files detected in %USERPROFILE%\\OneDrive".to_string();
            steps.push(CleanupExecutionStep {
                target_id: entry.id.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: detail.clone(),
            });
            on_progress(DebloatProgress {
                index,
                total,
                item_id: entry.id.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        }

        if entry
            .patterns
            .iter()
            .any(|p| is_protected_appx(p, ryzen_x3d))
        {
            let detail = "Blocked by immutable AppX / Ryzen X3D guard".to_string();
            steps.push(CleanupExecutionStep {
                target_id: entry.id.clone(),
                dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: detail.clone(),
            });
            on_progress(DebloatProgress {
                index,
                total,
                item_id: entry.id.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        }

        let mut logs = Vec::new();
        let mut ok = true;

        match entry.special_removal.as_deref() {
            Some("onedrive_win32") if !execute_onedrive_win32_removal(dry_run, &mut logs) => {
                ok = false;
            }
            Some("edge_browser_keep_webview2")
                if !execute_edge_browser_removal_keep_webview2(dry_run, &mut logs) =>
            {
                ok = false;
            }
            _ => {}
        }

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

        let detail = logs.join(" | ");
        steps.push(CleanupExecutionStep {
            target_id: entry.id.clone(),
            dry_run,
            success: ok,
            bytes_freed: 0,
            files_deleted: 0,
            skipped_locked: 0,
            skipped_recent: 0,
            scheduled_reboot: 0,
            detail: detail.clone(),
        });
        on_progress(DebloatProgress {
            index,
            total,
            item_id: entry.id.clone(),
            phase: "done".into(),
            success: Some(ok),
            detail,
            dry_run,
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
