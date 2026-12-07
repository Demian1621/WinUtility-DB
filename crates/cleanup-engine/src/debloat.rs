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
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed));
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let default_od = home.join("OneDrive");
        if !candidates.contains(&default_od) {
            candidates.push(default_od);
        }
        if let Ok(entries) = std::fs::read_dir(&home) {
            for ent in entries.flatten() {
                let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if name.starts_with("onedrive") && ent.path().is_dir() && !candidates.contains(&ent.path()) {
                    candidates.push(ent.path());
                }
            }
        }
    }

    for dir in candidates {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            if entries
                .flatten()
                .any(|e| !e.file_name().to_string_lossy().eq_ignore_ascii_case("desktop.ini"))
            {
                return true;
            }
        }
    }
    false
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
    let mut base_dirs: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files\Microsoft OneDrive"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft OneDrive"),
    ];
    if let Some(local) = dirs::data_local_dir() {
        base_dirs.push(local.join("Microsoft").join("OneDrive"));
    }
    for base in base_dirs {
        let direct = base.join("OneDriveSetup.exe");
        if direct.exists() && !setups.contains(&direct) {
            setups.push(direct);
        }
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
    let local_exists = dirs::data_local_dir()
        .map(|local| local.join("Microsoft").join("OneDrive").join("OneDrive.exe").exists())
        .unwrap_or(false);
    let program_files_exists = [
        r"C:\Program Files\Microsoft OneDrive\OneDrive.exe",
        r"C:\Program Files (x86)\Microsoft OneDrive\OneDrive.exe",
    ]
    .into_iter()
    .any(|raw| PathBuf::from(raw).exists());
    let hkcu_exists = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OneDriveSetup.exe")
        .is_ok();
    local_exists || program_files_exists || hkcu_exists
}

fn parse_dotted_version(name: &str) -> Option<Vec<u32>> {
    let parts: Vec<u32> = name
        .split('.')
        .map(|seg| seg.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

fn find_edge_setup_exe() -> Option<PathBuf> {
    // Strictly inspect Microsoft\Edge\Application — NEVER EdgeWebView!
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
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
                    let ver = parse_dotted_version(&ent.file_name().to_string_lossy())
                        .unwrap_or_else(|| vec![0]);
                    let replace = best
                        .as_ref()
                        .map(|(cur_ver, _)| ver > *cur_ver)
                        .unwrap_or(true);
                    if replace {
                        best = Some((ver, setup));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn is_edge_browser_installed() -> bool {
    [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]
    .into_iter()
    .any(|raw| PathBuf::from(raw).exists())
}

pub fn is_webview2_present() -> bool {
    let webview_app = PathBuf::from(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application");
    if let Ok(entries) = std::fs::read_dir(&webview_app) {
        if entries.flatten().any(|e| e.path().join("msedgewebview2.exe").exists()) {
            return true;
        }
    }
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hklm_present = [
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    ]
    .into_iter()
    .any(|sub| {
        hklm.open_subkey(sub)
            .and_then(|k| k.get_value::<String, _>("pv"))
            .map(|v| {
                let t = v.trim();
                !t.is_empty() && t != "0.0.0.0"
            })
            .unwrap_or(false)
    });
    if hklm_present {
        return true;
    }
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")
        .and_then(|k| k.get_value::<String, _>("pv"))
        .map(|v| {
            let t = v.trim();
            !t.is_empty() && t != "0.0.0.0"
        })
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
        let mut appx_matched = Vec::new();
        for pat in &entry.patterns {
            for pkg in &installed_pkgs {
                if appx_pattern_matches(pkg, pat) && !appx_matched.contains(pkg) {
                    appx_matched.push(pkg.clone());
                }
            }
        }

        let mut matched = appx_matched.clone();
        if entry.special_removal.as_deref() == Some("onedrive_win32") && is_onedrive_win32_installed() {
            matched.push("OneDriveSetup.exe (Win32)".to_string());
        } else if entry.special_removal.as_deref() == Some("edge_browser_keep_webview2")
            && is_edge_browser_installed()
        {
            matched.push("Microsoft Edge Browser (WebView2 protected)".to_string());
        }

        // Only evaluate immutable_blacklist against actual AppX package names & manifest patterns,
        // NEVER against synthetic UI display labels (e.g. "WebView2 protected" on edge_browser_safe).
        let protected_hit = appx_matched.iter().any(|m| is_protected_appx(m, ryzen_x3d))
            || entry.patterns.iter().any(|p| is_protected_appx(p, ryzen_x3d));

        let blocked_reason = if entry.onedrive_sync_guard && onedrive_files {
            Some("onedrive_local_files".to_string())
        } else if protected_hit {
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
    let mut bin_ok = setups.is_empty();
    if setups.is_empty() {
        logs.push("OneDriveSetup.exe not found; applying Explorer unpin and sync policies.".into());
    } else {
        for bin in setups {
            match Command::new(&bin)
                .arg("/uninstall")
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                Ok(out) => {
                    if out.status.success() {
                        bin_ok = true;
                    }
                    logs.push(format!(
                        "{} /uninstall -> exit {:?}",
                        bin.display(),
                        out.status.code()
                    ));
                }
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
    bin_ok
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
                // Edge Chromium installer returns 0 or 19 (UNINSTALL_SUCCESSFUL)
                let code = out.status.code();
                if !matches!(code, Some(0) | Some(19)) {
                    ok = false;
                }
                logs.push(format!(
                    "{} --uninstall --system-level --force-uninstall -> exit {:?}",
                    setup_exe.display(),
                    code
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
                let x3d_guard_flag = if ryzen_x3d { "1" } else { "0" };
                let blacklist_joined = IMMUTABLE_APPX_BLACKLIST.join(",");
                let ps = r#"$ErrorActionPreference = 'Stop'
$pat = $env:WINUTILITY_APPX_PAT
$blocked = @($env:WINUTILITY_APPX_BLOCKLIST -split ',')
if ($env:WINUTILITY_X3D_GUARD -eq '1') { $blocked += 'xboxgamingoverlay' }
$isBlocked = { param($n) $l = ([string]$n).ToLowerInvariant(); foreach ($b in $blocked) { if ($b -and $l.Contains($b)) { return $true } }; return $false }
foreach ($p in (Get-AppxPackage -Name "$pat*" -ErrorAction SilentlyContinue)) {
  if (-not (& $isBlocked $p.Name)) { Remove-AppxPackage -Package $p.PackageFullName -ErrorAction Stop }
}
foreach ($p in (Get-AppxPackage -Name "$pat*" -AllUsers -ErrorAction SilentlyContinue)) {
  if (-not (& $isBlocked $p.Name)) { Remove-AppxPackage -Package $p.PackageFullName -AllUsers -ErrorAction Stop }
}
foreach ($p in (Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -like "$pat*" })) {
  if (-not (& $isBlocked $p.DisplayName)) { Remove-AppxProvisionedPackage -Online -PackageName $p.PackageName -ErrorAction Stop | Out-Null }
}
"#;
                for pat in &entry.patterns {
                    match Command::new("powershell.exe")
                        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
                        .env("WINUTILITY_APPX_PAT", pat)
                        .env("WINUTILITY_APPX_BLOCKLIST", &blacklist_joined)
                        .env("WINUTILITY_X3D_GUARD", x3d_guard_flag)
                        .creation_flags(CREATE_NO_WINDOW)
                        .output()
                    {
                        Ok(out) => {
                            if !out.status.success() {
                                ok = false;
                            }
                            let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            if err_txt.is_empty() {
                                logs.push(format!("AppX '{}' -> exit {:?}", pat, out.status.code()));
                            } else {
                                logs.push(format!(
                                    "AppX '{}' -> exit {:?}: {}",
                                    pat,
                                    out.status.code(),
                                    err_txt.chars().take(180).collect::<String>()
                                ));
                            }
                        }
                        Err(e) => {
                            ok = false;
                            logs.push(format!("AppX '{}' error: {}", pat, e));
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestorableCoreApp {
    pub id: String,
    pub package_pattern: String,
    pub winget_store_id: Option<String>,
    pub name_es: String,
    pub name_en: String,
    pub desc_es: String,
    pub desc_en: String,
    pub installed: bool,
}

struct CoreAppDef {
    id: &'static str,
    package_pattern: &'static str,
    winget_store_id: Option<&'static str>,
    name_es: &'static str,
    name_en: &'static str,
    desc_es: &'static str,
    desc_en: &'static str,
}

const CORE_RESTORABLE_APPS: &[CoreAppDef] = &[
    CoreAppDef {
        id: "microsoft_store",
        package_pattern: "Microsoft.WindowsStore",
        winget_store_id: None,
        name_es: "Microsoft Store",
        name_en: "Microsoft Store",
        desc_es: "Tienda oficial de apps y dependencias (wsreset -i / registro AppX).",
        desc_en: "Official Microsoft Store & framework downloader (wsreset -i / AppX register).",
    },
    CoreAppDef {
        id: "photos",
        package_pattern: "Microsoft.Windows.Photos",
        winget_store_id: Some("9WZDNCRFJBH4"),
        name_es: "Fotos de Windows (Photos)",
        name_en: "Windows Photos",
        desc_es: "Visor y editor nativo de imágenes de Windows.",
        desc_en: "Native Windows image viewer and editor.",
    },
    CoreAppDef {
        id: "calculator",
        package_pattern: "Microsoft.WindowsCalculator",
        winget_store_id: Some("9WZDNCRFHVN5"),
        name_es: "Calculadora de Windows",
        name_en: "Windows Calculator",
        desc_es: "Calculadora estándar, científica y de programador.",
        desc_en: "Standard, scientific and programmer calculator.",
    },
    CoreAppDef {
        id: "snipping_tool",
        package_pattern: "Microsoft.ScreenSketch",
        winget_store_id: Some("9MZ95KL8MR0L"),
        name_es: "Herramienta Recortes (Snipping Tool)",
        name_en: "Snipping Tool",
        desc_es: "Capturas de pantalla y grabación rápida (Win+Shift+S).",
        desc_en: "Screen capture and quick snipping utility (Win+Shift+S).",
    },
    CoreAppDef {
        id: "paint",
        package_pattern: "Microsoft.Paint",
        winget_store_id: Some("9PCFS5B6T72H"),
        name_es: "Microsoft Paint",
        name_en: "Microsoft Paint",
        desc_es: "Editor clásico/moderno de imágenes rápidas.",
        desc_en: "Built-in image editor.",
    },
    CoreAppDef {
        id: "notepad",
        package_pattern: "Microsoft.WindowsNotepad",
        winget_store_id: Some("9MSMLRH6LZF3"),
        name_es: "Bloc de Notas Moderno (Notepad)",
        name_en: "Windows Notepad",
        desc_es: "Bloc de notas con pestañas nativo de Windows.",
        desc_en: "Native tabbed text editor.",
    },
    CoreAppDef {
        id: "xbox_gamebar",
        package_pattern: "Microsoft.XboxGamingOverlay",
        winget_store_id: Some("9NZKPSTSNW4P"),
        name_es: "Xbox Game Bar (Esencial Ryzen X3D)",
        name_en: "Xbox Game Bar (Ryzen X3D Core)",
        desc_es: "Infraestructura de scheduling para juegos y Ryzen X3D Dual-CCD.",
        desc_en: "Gaming overlay and Ryzen X3D Dual-CCD scheduling core.",
    },
    CoreAppDef {
        id: "windows_terminal",
        package_pattern: "Microsoft.WindowsTerminal",
        winget_store_id: Some("9N0DX20HK701"),
        name_es: "Windows Terminal",
        name_en: "Windows Terminal",
        desc_es: "Terminal moderna con soporte PowerShell, CMD y WSL.",
        desc_en: "Modern terminal supporting PowerShell, CMD and WSL.",
    },
];

pub fn list_restorable_core_apps() -> Vec<RestorableCoreApp> {
    let installed_pkgs = query_installed_appx_names();
    CORE_RESTORABLE_APPS
        .iter()
        .map(|def| {
            let installed = installed_pkgs
                .iter()
                .any(|p| appx_pattern_matches(p, def.package_pattern));
            RestorableCoreApp {
                id: def.id.to_string(),
                package_pattern: def.package_pattern.to_string(),
                winget_store_id: def.winget_store_id.map(str::to_string),
                name_es: def.name_es.to_string(),
                name_en: def.name_en.to_string(),
                desc_es: def.desc_es.to_string(),
                desc_en: def.desc_en.to_string(),
                installed,
            }
        })
        .collect()
}

pub fn restore_core_app(app_id: &str, dry_run: bool) -> Result<CleanupExecutionStep, String> {
    let def = CORE_RESTORABLE_APPS
        .iter()
        .find(|d| d.id == app_id)
        .ok_or_else(|| format!("App '{}' is not in the core restore catalog.", app_id))?;

    if dry_run {
        return Ok(CleanupExecutionStep {
            target_id: def.id.into(),
            dry_run: true,
            success: true,
            bytes_freed: 0,
            files_deleted: 0,
            skipped_locked: 0,
            skipped_recent: 0,
            scheduled_reboot: 0,
            detail: format!(
                "[DRY-RUN] Would re-register '{}' or install via MS Store / WinGet",
                def.package_pattern
            ),
        });
    }

    let mut logs = Vec::new();
    let mut restored = false;

    // 1. Try local AppX manifest re-registration
    let reg_ps = format!(
        "$pkgs = @(Get-AppxPackage -AllUsers '{}*' -ErrorAction SilentlyContinue); foreach ($p in $pkgs) {{ if (Test-Path \"$($p.InstallLocation)\\AppXManifest.xml\") {{ Add-AppxPackage -DisableDevelopmentMode -Register \"$($p.InstallLocation)\\AppXManifest.xml\" -ErrorAction SilentlyContinue }} }}",
        def.package_pattern
    );
    if let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &reg_ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            logs.push("Tried AppX manifest re-registration.".to_string());
        }
    }

    let after_reg = query_installed_appx_names();
    if after_reg
        .iter()
        .any(|p| appx_pattern_matches(p, def.package_pattern))
    {
        restored = true;
    }

    // 2. Microsoft Store native wsreset -i fallback
    if !restored && def.id == "microsoft_store" {
        if let Ok(out) = Command::new("wsreset.exe")
            .arg("-i")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            logs.push(format!("Executed wsreset.exe -i -> exit {:?}", out.status.code()));
            restored = out.status.success();
        }
    }

    // 3. WinGet msstore fallback
    if !restored {
        if let Some(store_id) = def.winget_store_id {
            if let Ok(out) = Command::new("winget")
                .args([
                    "install",
                    "--id",
                    store_id,
                    "--source",
                    "msstore",
                    "--silent",
                    "--disable-interactivity",
                    "--accept-package-agreements",
                    "--accept-source-agreements",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                restored = out.status.success();
                logs.push(format!(
                    "winget install {} --source msstore -> exit {:?}",
                    store_id,
                    out.status.code()
                ));
            }
        }
    }

    Ok(CleanupExecutionStep {
        target_id: def.id.into(),
        dry_run: false,
        success: restored,
        bytes_freed: 0,
        files_deleted: 0,
        skipped_locked: 0,
        skipped_recent: 0,
        scheduled_reboot: 0,
        detail: if logs.is_empty() {
            if restored {
                format!("Restored {}", def.name_en)
            } else {
                format!("Could not restore {}", def.name_en)
            }
        } else {
            logs.join(" | ")
        },
    })
}
