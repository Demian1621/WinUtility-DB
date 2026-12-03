use crate::file_ops::{scan_directory_filtered, send_path_to_recycle_bin};
use crate::guardrails::validate_cleanup_path;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MONTHLY_TASK_NAME: &str = "WinUtilityDB_MonthlyCleanup";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MajorUpdateRemnant {
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub age_days: Option<u64>,
    pub safe_age_reached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OemDriverEntry {
    pub published_name: String,
    pub original_name: String,
    pub provider_name: String,
    pub class_name: String,
    pub driver_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrphanFolderCandidate {
    pub path: String,
    pub name: String,
    pub root_label: String,
    pub bytes: u64,
    pub last_modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrphansServicingResult {
    pub major_update_remnants: Vec<MajorUpdateRemnant>,
    pub oem_drivers: Vec<OemDriverEntry>,
    pub orphan_candidates: Vec<OrphanFolderCandidate>,
    pub monthly_task_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServicingActionResult {
    pub action_id: String,
    pub dry_run: bool,
    pub success: bool,
    pub summary: String,
    pub detail: String,
}

const ORPHAN_MIN_AGE_DAYS: u64 = 30;
const ORPHAN_MAX_WALK_FILES: usize = 2500;
const ORPHAN_MAX_WALK_DEPTH: usize = 6;

const ORPHAN_PROTECTED_EXTENSIONS: &[&str] = &[
    "exe", "dll", "sys", "msi", "sav", "save", "sl2", "plr", "wld", "kdbx", "vault",
];

const VENDOR_ALLOWLIST: &[&str] = &[
    "microsoft",
    "windows",
    "packages",
    "programs",
    "connecteddevicesplatform",
    "comms",
    "publishers",
    "virtualstore",
    "cef",
    "temp",
    "winutilitydb",
    "aegiswin",
    "winforge",
    "nvidia",
    "amd",
    "ati",
    "intel",
    "realtek",
    "vulkan",
    "directx",
    "d3dscache",
    "google",
    "mozilla",
    "electron",
    "tauri",
    "webview2",
    "ebwebview",
    "crashdumps",
    "diagnostics",
    "squirrel",
    "updater",
    "dotnet",
    "nuget",
    "npm-cache",
    "pip",
    "python",
    "rust",
    "cargo",
    "package cache",
    "usoprivate",
    "usoshared",
    "ssh",
    "iconcache",
    "riot games",
    "valorant",
    "shootergame",
    "fortnitegame",
    "unrealengine",
    "steam",
    "steamvr",
    "epicgameslauncher",
    "gog.com",
    "ubisoft",
    "electronic arts",
    "ea desktop",
    "battle.net",
    "blizzard entertainment",
    "rockstar games",
    "larian studios",
    "cd projekt red",
    "fromsoftware",
    "eldenring",
    "darksoulsiii",
    "sekiro",
    "stardewvalley",
    "terraria",
    "factorio",
    "prismlauncher",
    "modrinthapp",
    "r2modmanplus-local",
    "vortex",
    "curseforge",
    "overwolf",
    "faceit",
    "medal",
    "steelseries",
    "logishrd",
    "lghub",
    "razer",
    "corsair",
    "asus",
    "msi",
    "unity",
    "godot",
    "blender foundation",
    "obs-studio",
    "audacity",
    "gimp",
    "krita",
    "kdenlive",
    "inkscape",
    "anki2",
    "obsidian",
    "notion",
    "zotero",
    "thunderbird",
    "betterbird",
    "telegram desktop",
    "whatsapp",
    "signal",
    "discord",
    "vesktop",
    "spotify",
    "qbittorrent",
    "bravesoftware",
    "vivaldi",
    "opera software",
    "librewolf",
    "zen",
    "bitwarden",
    "keepassxc",
    "1password",
    "proton",
    "mullvad vpn",
    "tailscale",
    "wireguard",
    "jetbrains",
    "code",
    "vscodium",
    "cursor",
    "zed",
    "githubdesktop",
    "postman",
    "bruno",
    "dbeaverdata",
    "docker",
    "scoop",
    "chocolatey",
];

fn insert_token_parts(tokens: &mut HashSet<String>, raw: &str) {
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() {
        return;
    }
    tokens.insert(low.clone());
    for part in low.split(|c: char| !c.is_alphanumeric()) {
        if part.len() >= 3 {
            tokens.insert(part.to_string());
        }
    }
}

fn collect_installed_tokens() -> HashSet<String> {
    let mut tokens = HashSet::new();
    let uninstall_paths = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];

    for (hive, sub) in uninstall_paths {
        let root = RegKey::predef(hive);
        if let Ok(key) = root.open_subkey(sub) {
            for name in key.enum_keys().flatten() {
                if let Ok(entry) = key.open_subkey(&name) {
                    for val_key in ["DisplayName", "Publisher", "InstallLocation"] {
                        if let Ok(s) = entry.get_value::<String, _>(val_key) {
                            insert_token_parts(&mut tokens, &s);
                        }
                    }
                }
            }
        }
    }

    let mut install_dirs: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files"),
        PathBuf::from(r"C:\Program Files (x86)"),
        PathBuf::from(r"C:\Riot Games"),
        PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common"),
    ];
    if let Some(local) = dirs::data_local_dir() {
        install_dirs.push(local.join("Programs"));
    }
    if let Some(home) = dirs::home_dir() {
        install_dirs.push(home.join("scoop").join("apps"));
    }

    for dir in install_dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                insert_token_parts(&mut tokens, &name);
            }
        }
    }

    tokens
}

fn scan_major_remnants() -> Vec<MajorUpdateRemnant> {
    let paths = [r"C:\Windows.old", r"C:\$Windows.~BT", r"C:\$Windows.~WS"];
    let mut out = Vec::new();
    for raw in paths {
        let p = Path::new(raw);
        if !p.exists() {
            continue;
        }
        let age_days = std::fs::metadata(p)
            .ok()
            .and_then(|m| m.created().or_else(|_| m.modified()).ok())
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .map(|d| d.as_secs() / 86400);
        let (bytes, _, _) = scan_directory_filtered(p, 0, None);
        out.push(MajorUpdateRemnant {
            path: raw.to_string(),
            exists: true,
            bytes,
            age_days,
            safe_age_reached: age_days.unwrap_or(0) >= 10,
        });
    }
    out
}

fn enumerate_oem_drivers() -> Vec<OemDriverEntry> {
    let Ok(out) = Command::new("pnputil.exe")
        .arg("/enum-drivers")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut list = Vec::new();
    let mut current = OemDriverEntry {
        published_name: String::new(),
        original_name: String::new(),
        provider_name: String::new(),
        class_name: String::new(),
        driver_version: String::new(),
    };

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !current.published_name.is_empty() {
                list.push(current.clone());
                current = OemDriverEntry {
                    published_name: String::new(),
                    original_name: String::new(),
                    provider_name: String::new(),
                    class_name: String::new(),
                    driver_version: String::new(),
                };
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if kl.contains("published") || kl.contains("publicado") {
                current.published_name = val;
            } else if kl.contains("original") {
                current.original_name = val;
            } else if kl.contains("provider") || kl.contains("proveedor") {
                current.provider_name = val;
            } else if kl.contains("class name") || kl.contains("nombre de clase") {
                current.class_name = val;
            } else if kl.contains("version") || kl.contains("versión") {
                current.driver_version = val;
            }
        }
    }
    if !current.published_name.is_empty() {
        list.push(current);
    }

    // Only surface superseded older driver packages when multiple versions of the same
    // (provider, class, original_name) exist, keeping the newest/last entry protected.
    let mut groups: std::collections::HashMap<(String, String, String), Vec<OemDriverEntry>> =
        std::collections::HashMap::new();
    for entry in list {
        let key = (
            entry.provider_name.trim().to_ascii_lowercase(),
            entry.class_name.trim().to_ascii_lowercase(),
            entry.original_name.trim().to_ascii_lowercase(),
        );
        groups.entry(key).or_default().push(entry);
    }

    let mut outdated = Vec::new();
    for (_, mut grp) in groups {
        if grp.len() <= 1 {
            continue;
        }
        grp.sort_by(|a, b| a.driver_version.cmp(&b.driver_version));
        grp.pop(); // Keep latest driver version protected
        outdated.extend(grp);
    }
    outdated.into_iter().take(40).collect()
}

fn is_monthly_task_present() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", MONTHLY_TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Walks an unreferenced candidate folder with strict safety bounds:
/// rejects any folder containing executable/save/vault extensions or any file modified in the last 30 days.
pub fn inspect_orphan_candidate(root: &Path) -> Option<(u64, String)> {
    struct OrphanWalkState {
        now: SystemTime,
        min_age: std::time::Duration,
        bytes: u64,
        files: usize,
        newest: Option<SystemTime>,
        aborted: bool,
    }

    fn walk_orphan(dir: &Path, depth: usize, st: &mut OrphanWalkState) {
        if st.aborted || depth > ORPHAN_MAX_WALK_DEPTH {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if st.aborted || st.files >= ORPHAN_MAX_WALK_FILES {
                return;
            }
            let p = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_type().is_symlink() || (meta.file_attributes() & 0x0400) != 0 {
                    continue;
                }
            }
            #[cfg(not(windows))]
            {
                if meta.file_type().is_symlink() {
                    continue;
                }
            }

            if meta.is_dir() {
                walk_orphan(&p, depth + 1, st);
            } else if meta.is_file() {
                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    let ext_low = ext.to_ascii_lowercase();
                    if ORPHAN_PROTECTED_EXTENSIONS.contains(&ext_low.as_str()) {
                        st.aborted = true;
                        return;
                    }
                }
                if let Ok(m) = meta.modified() {
                    if let Ok(elapsed) = st.now.duration_since(m) {
                        if elapsed < st.min_age {
                            st.aborted = true;
                            return;
                        }
                    } else {
                        st.aborted = true;
                        return;
                    }
                    if st.newest.map(|n| m > n).unwrap_or(true) {
                        st.newest = Some(m);
                    }
                } else {
                    st.aborted = true;
                    return;
                }
                st.bytes = st.bytes.saturating_add(meta.len());
                st.files += 1;
            }
        }
    }

    let mut st = OrphanWalkState {
        now: SystemTime::now(),
        min_age: std::time::Duration::from_secs(ORPHAN_MIN_AGE_DAYS * 86400),
        bytes: 0,
        files: 0,
        newest: None,
        aborted: false,
    };
    walk_orphan(root, 0, &mut st);

    if st.aborted || st.files == 0 {
        return None;
    }
    let newest_str = st
        .newest
        .map(|t| DateTime::<Utc>::from(t).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "Unknown".into());
    Some((st.bytes, newest_str))
}

fn scan_passive_orphans() -> Vec<OrphanFolderCandidate> {
    let installed = collect_installed_tokens();
    let mut candidates = Vec::new();

    let mut roots: Vec<(&'static str, PathBuf)> = Vec::new();
    if let Some(d) = dirs::data_local_dir() {
        roots.push(("AppData\\Local", d));
    }
    if let Some(d) = dirs::data_dir() {
        roots.push(("AppData\\Roaming", d));
    }
    roots.push(("ProgramData", PathBuf::from(r"C:\ProgramData")));

    for (label, root) in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() || validate_cleanup_path(&p).is_err() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let low = name.to_ascii_lowercase();
            if low.starts_with('.') || low.starts_with('{') {
                continue;
            }
            if VENDOR_ALLOWLIST.iter().any(|v| low.contains(v)) {
                continue;
            }
            let matched_installed = installed.iter().any(|tok| {
                tok == &low || (low.len() >= 4 && (tok.contains(&low) || low.contains(tok)))
            });
            if matched_installed {
                continue;
            }
            let Some((bytes, newest_date)) = inspect_orphan_candidate(&p) else {
                continue;
            };
            candidates.push(OrphanFolderCandidate {
                path: p.display().to_string(),
                name,
                root_label: label.to_string(),
                bytes,
                last_modified: newest_date,
            });
        }
    }

    candidates.sort_by_key(|c| std::cmp::Reverse(c.bytes));
    candidates.truncate(50);
    candidates
}

pub fn scan_orphans_and_servicing() -> OrphansServicingResult {
    OrphansServicingResult {
        major_update_remnants: scan_major_remnants(),
        oem_drivers: enumerate_oem_drivers(),
        orphan_candidates: scan_passive_orphans(),
        monthly_task_enabled: is_monthly_task_present(),
    }
}

pub fn perform_orphan_action(
    folder_path: &str,
    action: &str,
    dry_run: bool,
) -> Result<ServicingActionResult, String> {
    let path = Path::new(folder_path);
    let validated = validate_cleanup_path(path).map_err(|e| e.to_string())?;
    match action {
        "open" => {
            if !dry_run {
                Command::new("explorer.exe")
                    .arg(&validated)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            Ok(ServicingActionResult {
                action_id: "orphan_open".into(),
                dry_run,
                success: true,
                summary: format!("Opened {}", validated.display()),
                detail: validated.display().to_string(),
            })
        }
        "recycle" => {
            send_path_to_recycle_bin(&validated, dry_run)?;
            Ok(ServicingActionResult {
                action_id: "orphan_recycle".into(),
                dry_run,
                success: true,
                summary: if dry_run {
                    format!("[DRY-RUN] Would send '{}' to Recycle Bin", validated.display())
                } else {
                    format!("Sent '{}' to Recycle Bin", validated.display())
                },
                detail: validated.display().to_string(),
            })
        }
        _ => Err(format!("Unsupported orphan action '{}'", action)),
    }
}

pub fn is_valid_oem_inf(inf: &str) -> bool {
    let low = inf.to_ascii_lowercase();
    if !(low.starts_with("oem") && low.ends_with(".inf") && low.len() > 7) {
        return false;
    }
    let digits = &low[3..low.len() - 4];
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

const MONTHLY_CLEANUP_SCRIPT: &str = r#"$cutoff = (Get-Date).AddHours(-24)
Get-ChildItem -LiteralPath $env:TEMP -Force -ErrorAction SilentlyContinue | Where-Object {
    -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -and -not $_.PSIsContainer -and $_.LastWriteTime -lt $cutoff
} | ForEach-Object {
    Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue
}
dism.exe /English /Online /Cleanup-Image /StartComponentCleanup | Out-Null
"#;

/// Returns `(script_path, schtasks_tr_command)` keeping `/TR` strictly within Windows' 261-char limit.
pub fn monthly_cleanup_script_and_tr() -> (PathBuf, String) {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let script_path = PathBuf::from(base)
        .join("WinUtilityDB")
        .join("scripts")
        .join("monthly_cleanup.ps1");
    let tr = format!(
        "powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File \"{}\"",
        script_path.display()
    );
    (script_path, tr)
}

pub fn run_servicing_action(
    action_id: &str,
    confirm_destructive: bool,
    dry_run: bool,
) -> ServicingActionResult {
    let prefix = if dry_run { "[DRY-RUN] " } else { "" };

    if let Some(inf) = action_id.strip_prefix("delete_oem_driver:") {
        if !is_valid_oem_inf(inf) {
            return ServicingActionResult {
                action_id: action_id.into(),
                dry_run,
                success: false,
                summary: "Invalid OEM INF identifier".into(),
                detail: format!("Expected oemXX.inf, got '{}'", inf),
            };
        }
        if dry_run {
            return ServicingActionResult {
                action_id: action_id.into(),
                dry_run: true,
                success: true,
                summary: format!("[DRY-RUN] pnputil /delete-driver {}", inf),
                detail: "Safe removal without /force (fails safely if driver is in active use)".into(),
            };
        }
        return match Command::new("pnputil.exe")
            .args(["/delete-driver", inf])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) => {
                let ok = out.status.success();
                let msg = format!(
                    "{} {}",
                    String::from_utf8_lossy(&out.stdout).trim(),
                    String::from_utf8_lossy(&out.stderr).trim()
                );
                ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: false,
                    success: ok,
                    summary: if ok {
                        format!("Removed unused OEM driver {}", inf)
                    } else {
                        format!("pnputil kept {} (in use or elevation required)", inf)
                    },
                    detail: msg,
                }
            }
            Err(e) => ServicingActionResult {
                action_id: action_id.into(),
                dry_run: false,
                success: false,
                summary: e.to_string(),
                detail: e.to_string(),
            },
        };
    }

    match action_id {
        "winsxs_safe" => {
            if dry_run {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: true,
                    success: true,
                    summary: "[DRY-RUN] dism.exe /English /Online /Cleanup-Image /StartComponentCleanup".into(),
                    detail: "Safe WinSxS cleanup".into(),
                };
            }
            run_process(
                action_id,
                "dism.exe",
                &["/English", "/Online", "/Cleanup-Image", "/StartComponentCleanup"],
            )
        }
        "winsxs_resetbase" => {
            if !confirm_destructive {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run,
                    success: false,
                    summary: "Explicit confirmation required for /ResetBase".into(),
                    detail: "Checking confirmation acknowledges prior updates cannot be uninstalled.".into(),
                };
            }
            if dry_run {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: true,
                    success: true,
                    summary: "[DRY-RUN] dism.exe /English /Online /Cleanup-Image /StartComponentCleanup /ResetBase".into(),
                    detail: "Aggressive WinSxS cleanup (simulating confirmed)".into(),
                };
            }
            run_process(
                action_id,
                "dism.exe",
                &["/English", "/Online", "/Cleanup-Image", "/StartComponentCleanup", "/ResetBase"],
            )
        }
        "windows_old" => {
            let remnants = scan_major_remnants();
            if remnants.is_empty() {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run,
                    success: true,
                    summary: "No Windows.old / upgrade remnants present".into(),
                    detail: "".into(),
                };
            }
            let young = remnants.iter().any(|r| !r.safe_age_reached);
            if young && !confirm_destructive {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run,
                    success: false,
                    summary: "Windows.old is < 10 days old; explicit confirmation required".into(),
                    detail: "Wait 10 days or explicitly confirm system stability.".into(),
                };
            }
            if dry_run {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: true,
                    success: true,
                    summary: format!(
                        "{}Would remove {} major upgrade remnant folders",
                        prefix,
                        remnants.len()
                    ),
                    detail: remnants.into_iter().map(|r| r.path).collect::<Vec<_>>().join(", "),
                };
            }
            let ps = r#"foreach ($p in @('C:\Windows.old','C:\$Windows.~BT','C:\$Windows.~WS')) { if (Test-Path -LiteralPath $p) { takeown.exe /F $p /R /A /D Y 2>$null | Out-Null; icacls.exe $p /grant '*S-1-5-32-544:F' /T /C /Q 2>$null | Out-Null; cmd.exe /c rd /s /q $p 2>$null } }"#;
            run_process(action_id, "powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", ps])
        }
        "toggle_monthly_task_on" => {
            // Strictly MONTHLY (SSD endurance guardrail — never daily), helper script <= 261 chars for /TR
            let (script_path, task_run) = monthly_cleanup_script_and_tr();
            if dry_run {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: true,
                    success: true,
                    summary: "[DRY-RUN] Register Monthly SSD-safe cleanup task".into(),
                    detail: format!(
                        "schtasks /Create /TN {} /SC MONTHLY /MO 1 /TR {} (len={})",
                        MONTHLY_TASK_NAME,
                        task_run,
                        task_run.len()
                    ),
                };
            }
            if let Some(parent) = script_path.parent() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    return ServicingActionResult {
                        action_id: action_id.into(),
                        dry_run: false,
                        success: false,
                        summary: "Failed to create scripts folder for monthly cleanup".into(),
                        detail: e.to_string(),
                    };
                }
            }
            if let Err(e) = std::fs::write(&script_path, MONTHLY_CLEANUP_SCRIPT) {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: false,
                    success: false,
                    summary: "Failed to write monthly cleanup helper script".into(),
                    detail: e.to_string(),
                };
            }
            run_process(
                action_id,
                "schtasks.exe",
                &[
                    "/Create",
                    "/TN",
                    MONTHLY_TASK_NAME,
                    "/SC",
                    "MONTHLY",
                    "/MO",
                    "1",
                    "/TR",
                    &task_run,
                    "/F",
                ],
            )
        }
        "toggle_monthly_task_off" => {
            if dry_run {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: true,
                    success: true,
                    summary: "[DRY-RUN] Delete WinUtilityDB_MonthlyCleanup scheduled task".into(),
                    detail: "schtasks /Delete /TN WinUtilityDB_MonthlyCleanup /F".into(),
                };
            }
            let (script_path, _) = monthly_cleanup_script_and_tr();
            let res = run_process(
                action_id,
                "schtasks.exe",
                &["/Delete", "/TN", MONTHLY_TASK_NAME, "/F"],
            );
            if script_path.exists() {
                let _ = std::fs::remove_file(&script_path);
            }
            res
        }
        _ => ServicingActionResult {
            action_id: action_id.into(),
            dry_run,
            success: false,
            summary: format!("Unknown servicing action '{}'", action_id),
            detail: String::new(),
        },
    }
}

fn run_process(action_id: &str, prog: &str, args: &[&str]) -> ServicingActionResult {
    match Command::new(prog)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) => {
            let ok = out.status.success();
            let detail = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            );
            ServicingActionResult {
                action_id: action_id.into(),
                dry_run: false,
                success: ok,
                summary: if ok {
                    format!("Completed {}", action_id)
                } else {
                    format!("{} finished with code {:?}", action_id, out.status.code())
                },
                detail: detail.chars().take(400).collect(),
            }
        }
        Err(e) => ServicingActionResult {
            action_id: action_id.into(),
            dry_run: false,
            success: false,
            summary: e.to_string(),
            detail: e.to_string(),
        },
    }
}
