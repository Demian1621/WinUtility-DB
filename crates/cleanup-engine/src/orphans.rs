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
    "exe", "dll", "sys", "msi", "sav", "save", "sl2", "plr", "wld", "kdbx", "vault", "db",
    "sqlite", "sqlite3", "pem", "key", "gpg", "pfx", "p12", "mcworld",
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

fn major_remnant_paths() -> Vec<PathBuf> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let root = format!(r"{}\", drive.trim_end_matches(['\\', '/']));
    ["Windows.old", "$Windows.~BT", "$Windows.~WS"]
        .into_iter()
        .map(|sub| PathBuf::from(&root).join(sub))
        .collect()
}

fn scan_major_remnants() -> Vec<MajorUpdateRemnant> {
    let mut out = Vec::new();
    for p in major_remnant_paths() {
        if !p.exists() {
            continue;
        }
        let age_days = std::fs::metadata(&p)
            .ok()
            .and_then(|m| m.created().or_else(|_| m.modified()).ok())
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .map(|d| d.as_secs() / 86400);
        let (bytes, _, _) = scan_directory_filtered(&p, 0, None);
        out.push(MajorUpdateRemnant {
            path: p.display().to_string(),
            exists: true,
            bytes,
            age_days,
            safe_age_reached: age_days.unwrap_or(0) >= 10,
        });
    }
    out
}

pub fn parse_driver_date_version(raw: &str) -> Option<(u32, u32, u32, [u32; 4])> {
    let mut parts = raw.split_whitespace();
    let date_tok = parts.next()?;
    let ver_tok = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    let mut date_it = date_tok.split('/');
    let month: u32 = date_it.next()?.parse().ok()?;
    let day: u32 = date_it.next()?.parse().ok()?;
    let year: u32 = date_it.next()?.parse().ok()?;
    if date_it.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1990 {
        return None;
    }

    let ver_nums: Vec<u32> = ver_tok
        .split('.')
        .map(|s| s.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if ver_nums.is_empty() || ver_nums.len() > 4 {
        return None;
    }
    let mut ver = [0u32; 4];
    for (i, v) in ver_nums.into_iter().enumerate() {
        ver[i] = v;
    }
    Some((year, month, day, ver))
}

pub fn parse_pnputil_drivers_output(text: &str) -> Vec<OemDriverEntry> {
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
            if kl.contains("published") || kl.contains("publicado") || is_valid_oem_inf(&val) {
                if current.published_name.is_empty() {
                    current.published_name = val;
                }
            } else if kl.contains("original")
                || (val.to_ascii_lowercase().ends_with(".inf") && !is_valid_oem_inf(&val))
            {
                if current.original_name.is_empty() {
                    current.original_name = val;
                }
            } else if kl.contains("provider") || kl.contains("proveedor") {
                current.provider_name = val;
            } else if kl.contains("class name") || kl.contains("nombre de clase") {
                current.class_name = val;
            } else if kl.contains("version")
                || kl.contains("versi")
                || parse_driver_date_version(&val).is_some()
            {
                current.driver_version = val;
            }
        }
    }
    if !current.published_name.is_empty() {
        list.push(current);
    }

    // Only surface superseded older driver packages when multiple versions of the same
    // (provider, class, original_name) exist, keeping the newest entry protected.
    let mut groups: std::collections::HashMap<(String, String, String), Vec<OemDriverEntry>> =
        std::collections::HashMap::new();
    for entry in list {
        let key = (
            entry
                .provider_name
                .trim()
                .trim_end_matches('.')
                .to_ascii_lowercase(),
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
        // Fail-closed: if any entry lacks a parseable date+version tuple, skip the group
        // instead of risking deleting the newest driver.
        if grp
            .iter()
            .any(|e| parse_driver_date_version(&e.driver_version).is_none())
        {
            continue;
        }
        grp.sort_by(|a, b| {
            let ka = parse_driver_date_version(&a.driver_version);
            let kb = parse_driver_date_version(&b.driver_version);
            ka.cmp(&kb)
        });
        grp.pop(); // Keep genuinely newest driver version protected
        outdated.extend(grp);
    }
    outdated.sort_by(|a, b| a.published_name.cmp(&b.published_name));
    outdated.into_iter().take(40).collect()
}

const CP850_UPPER: [char; 128] = [
    '\u{00C7}', '\u{00FC}', '\u{00E9}', '\u{00E2}', '\u{00E4}', '\u{00E0}', '\u{00E5}', '\u{00E7}',
    '\u{00EA}', '\u{00EB}', '\u{00E8}', '\u{00EF}', '\u{00EE}', '\u{00EC}', '\u{00C4}', '\u{00C5}',
    '\u{00C9}', '\u{00E6}', '\u{00C6}', '\u{00F4}', '\u{00F6}', '\u{00F2}', '\u{00FB}', '\u{00F9}',
    '\u{00FF}', '\u{00D6}', '\u{00DC}', '\u{00F8}', '\u{00A3}', '\u{00D8}', '\u{00D7}', '\u{0192}',
    '\u{00E1}', '\u{00ED}', '\u{00F3}', '\u{00FA}', '\u{00F1}', '\u{00D1}', '\u{00AA}', '\u{00BA}',
    '\u{00BF}', '\u{00AE}', '\u{00AC}', '\u{00BD}', '\u{00BC}', '\u{00A1}', '\u{00AB}', '\u{00BB}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{00C1}', '\u{00C2}', '\u{00C0}',
    '\u{00A9}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{00A2}', '\u{00A5}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{00E3}', '\u{00C3}',
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{00A4}',
    '\u{00F0}', '\u{00D0}', '\u{00CA}', '\u{00CB}', '\u{00C8}', '\u{0131}', '\u{00CD}', '\u{00CE}',
    '\u{00CF}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{00A6}', '\u{00CC}', '\u{2580}',
    '\u{00D3}', '\u{00DF}', '\u{00D4}', '\u{00D2}', '\u{00F5}', '\u{00D5}', '\u{00B5}', '\u{00FE}',
    '\u{00DE}', '\u{00DA}', '\u{00DB}', '\u{00D9}', '\u{00FD}', '\u{00DD}', '\u{00AF}', '\u{00B4}',
    '\u{00AD}', '\u{00B1}', '\u{2017}', '\u{00BE}', '\u{00B6}', '\u{00A7}', '\u{00F7}', '\u{00B8}',
    '\u{00B0}', '\u{00A8}', '\u{00B7}', '\u{00B9}', '\u{00B3}', '\u{00B2}', '\u{25A0}', '\u{00A0}',
];

/// Decodes Windows console CLI output (`pnputil.exe`) preserving UTF-8 when valid and falling
/// back to OEM Code Page 850 (Multilingual Latin 1) for localized Spanish/European accents.
pub fn decode_oem_output(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(CP850_UPPER[(b - 0x80) as usize]);
        }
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
    let text = decode_oem_output(&out.stdout);
    parse_pnputil_drivers_output(&text)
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
        if st.aborted {
            return;
        }
        if depth > ORPHAN_MAX_WALK_DEPTH {
            st.aborted = true;
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            st.aborted = true;
            return;
        };
        for entry in entries.flatten() {
            if st.aborted {
                return;
            }
            if st.files >= ORPHAN_MAX_WALK_FILES {
                st.aborted = true;
                return;
            }
            let p = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                st.aborted = true;
                return;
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
    if !validated.is_dir() {
        return Err("Orphan target must be an existing directory".into());
    }
    let display_path = crate::guardrails::strip_verbatim_prefix(&validated);
    match action {
        "open" => {
            if !dry_run {
                Command::new("explorer.exe")
                    .arg(&display_path)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            Ok(ServicingActionResult {
                action_id: "orphan_open".into(),
                dry_run,
                success: true,
                summary: format!("Opened {}", display_path.display()),
                detail: display_path.display().to_string(),
            })
        }
        "recycle" => {
            send_path_to_recycle_bin(&validated, dry_run)?;
            Ok(ServicingActionResult {
                action_id: "orphan_recycle".into(),
                dry_run,
                success: true,
                summary: if dry_run {
                    format!("[DRY-RUN] Would send '{}' to Recycle Bin", display_path.display())
                } else {
                    format!("Sent '{}' to Recycle Bin", display_path.display())
                },
                detail: display_path.display().to_string(),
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
        .join("system_scripts")
        .join("monthly_cleanup.ps1");
    let tr = format!(
        "powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File \"{}\"",
        script_path.display()
    );
    (script_path, tr)
}

fn harden_system_scripts_acl(dir: &Path, script: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create hardened scripts dir: {}", e))?;
    let dir_str = dir.to_string_lossy().to_string();
    let out_dir = Command::new("icacls.exe")
        .args([
            &dir_str,
            "/inheritance:r",
            "/grant:r",
            "*S-1-5-18:(OI)(CI)F",
            "/grant:r",
            "*S-1-5-32-544:(OI)(CI)F",
            "/grant:r",
            "*S-1-5-32-545:(OI)(CI)RX",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if !out_dir.status.success() {
        return Err(format!(
            "icacls folder ACL failed: {} {}",
            String::from_utf8_lossy(&out_dir.stdout).trim(),
            String::from_utf8_lossy(&out_dir.stderr).trim()
        ));
    }
    if script.exists() {
        let script_str = script.to_string_lossy().to_string();
        let out_file = Command::new("icacls.exe")
            .args([
                &script_str,
                "/inheritance:r",
                "/grant:r",
                "*S-1-5-18:F",
                "/grant:r",
                "*S-1-5-32-544:F",
                "/grant:r",
                "*S-1-5-32-545:RX",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out_file.status.success() {
            return Err(format!(
                "icacls script ACL failed: {} {}",
                String::from_utf8_lossy(&out_file.stdout).trim(),
                String::from_utf8_lossy(&out_file.stderr).trim()
            ));
        }
    }
    Ok(())
}

fn is_reparse_meta(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || (meta.file_attributes() & 0x0400) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn is_directory_node(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0010;
        meta.is_dir() || (meta.file_attributes() & FILE_ATTRIBUTE_DIRECTORY) != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_dir()
    }
}

fn clear_readonly_attribute(path: &Path) {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_NORMAL};
        let wide: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let _ = SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_NORMAL);
        }
    }
}

fn take_single_item_ownership(path: &Path) {
    let p_str = path.to_string_lossy().to_string();
    let _ = Command::new("takeown.exe")
        .args(["/F", &p_str, "/A"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let _ = Command::new("icacls.exe")
        .args([&p_str, "/grant", "*S-1-5-32-544:F", "/L", "/Q"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

/// Safely removes `Windows.old` / `$Windows.~BT` / `$Windows.~WS` without ever following
/// NTFS junctions or symlinks into live OS directories (`Users`, `ProgramData`).
pub fn remove_upgrade_remnant_safe(root: &Path) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }

    fn delete_item(path: &Path, is_dir: bool) -> Result<(), String> {
        let try_remove = || -> std::io::Result<()> {
            if is_dir {
                std::fs::remove_dir(path)
            } else {
                std::fs::remove_file(path)
            }
        };

        match try_remove() {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                clear_readonly_attribute(path);
                if try_remove().is_ok() {
                    return Ok(());
                }
                take_single_item_ownership(path);
                clear_readonly_attribute(path);
                try_remove().map_err(|e2| format!("{}: {}", path.display(), e2))
            }
            Err(e) => Err(format!("{}: {}", path.display(), e)),
        }
    }

    fn walk_remove(path: &Path, depth: usize) -> Result<(), String> {
        if depth > 64 {
            return Err(format!("Max depth exceeded removing {}", path.display()));
        }
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| format!("{}: {}", path.display(), e))?;

        // Reparse point (junction/symlink): remove ONLY the link node itself, NEVER recurse.
        // Note: `meta.is_dir()` is false for directory junctions/symlinks in Rust stdlib, so check
        // `FILE_ATTRIBUTE_DIRECTORY` directly to invoke `RemoveDirectoryW` instead of `DeleteFileW`.
        let is_dir_node = is_directory_node(&meta);
        if is_reparse_meta(&meta) {
            return delete_item(path, is_dir_node);
        }

        if is_dir_node {
            let entries = match std::fs::read_dir(path) {
                Ok(e) => e,
                Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                    take_single_item_ownership(path);
                    std::fs::read_dir(path)
                        .map_err(|e2| format!("{}: {}", path.display(), e2))?
                }
                Err(err) => return Err(format!("{}: {}", path.display(), err)),
            };
            for entry in entries {
                let entry = entry.map_err(|e| format!("{}: {}", path.display(), e))?;
                walk_remove(&entry.path(), depth + 1)?;
            }
            delete_item(path, true)
        } else {
            delete_item(path, false)
        }
    }

    walk_remove(root, 0)?;
    if root.exists() {
        return Err(format!("Folder still exists after removal: {}", root.display()));
    }
    Ok(())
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
            let mut removed = Vec::new();
            let mut failed = Vec::new();
            for r in remnants {
                let p = Path::new(&r.path);
                match remove_upgrade_remnant_safe(p) {
                    Ok(()) => removed.push(r.path),
                    Err(err) => failed.push(err),
                }
            }
            let all_ok = failed.is_empty();
            ServicingActionResult {
                action_id: action_id.into(),
                dry_run: false,
                success: all_ok,
                summary: if all_ok {
                    format!("Removed {} upgrade remnant folders safely", removed.len())
                } else {
                    format!(
                        "Removed {} remnant(s), {} failed (Administrator/TrustedInstaller lock)",
                        removed.len(),
                        failed.len()
                    )
                },
                detail: if all_ok {
                    removed.join(", ")
                } else {
                    failed.join(" | ").chars().take(400).collect()
                },
            }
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
                        "schtasks /Create /TN {} /SC MONTHLY /MO 1 /RL HIGHEST /ST 03:00 /TR {} (len={})",
                        MONTHLY_TASK_NAME,
                        task_run,
                        task_run.len()
                    ),
                };
            }
            let Some(parent) = script_path.parent() else {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: false,
                    success: false,
                    summary: "Invalid monthly script directory".into(),
                    detail: String::new(),
                };
            };
            if let Err(e) = harden_system_scripts_acl(parent, &script_path)
                .and_then(|()| {
                    std::fs::write(&script_path, MONTHLY_CLEANUP_SCRIPT).map_err(|e| e.to_string())
                })
                .and_then(|()| harden_system_scripts_acl(parent, &script_path))
            {
                return ServicingActionResult {
                    action_id: action_id.into(),
                    dry_run: false,
                    success: false,
                    summary: "Failed to write and ACL-harden monthly cleanup script".into(),
                    detail: e,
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
                    "/RL",
                    "HIGHEST",
                    "/ST",
                    "03:00",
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
