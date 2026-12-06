use serde::{Deserialize, Serialize};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

fn is_reparse_entry(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderCacheTarget {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintenanceActionResult {
    pub action_id: String,
    pub dry_run: bool,
    pub success: bool,
    pub summary: String,
    pub logs: Vec<String>,
}

fn dir_stats(path: &Path) -> (u64, usize) {
    let Ok(root_meta) = std::fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if is_reparse_entry(&root_meta) {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut count = 0usize;
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if is_reparse_entry(&meta) {
            continue;
        }
        if meta.is_dir() {
            let (b, c) = dir_stats(&p);
            bytes += b;
            count += c;
        } else if meta.is_file() {
            bytes += meta.len();
            count += 1;
        }
    }
    (bytes, count)
}

fn clean_dir_contents(path: &Path) -> (usize, usize) {
    let Ok(root_meta) = std::fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if is_reparse_entry(&root_meta) {
        return (0, 0);
    }
    let mut deleted = 0usize;
    let mut locked = 0usize;
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if is_reparse_entry(&meta) {
            continue;
        }
        if meta.is_dir() {
            let (d, l) = clean_dir_contents(&p);
            deleted += d;
            locked += l;
            let _ = std::fs::remove_dir(&p);
        } else if meta.is_file() {
            if std::fs::remove_file(&p).is_ok() {
                deleted += 1;
            } else {
                locked += 1;
            }
        }
    }
    (deleted, locked)
}

pub fn shader_cache_locations() -> Vec<(&'static str, &'static str, &'static str, PathBuf)> {
    let local = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    let local_low = local
        .parent()
        .map(|p| p.join("LocalLow"))
        .unwrap_or_else(|| local.clone());

    vec![
        ("dx_cache", "DirectX Shader Cache", "Microsoft", local.join("D3DSCache")),
        ("nv_dxcache", "NVIDIA DXCache", "NVIDIA", local.join("NVIDIA").join("DXCache")),
        ("nv_glcache", "NVIDIA GLCache", "NVIDIA", local.join("NVIDIA").join("GLCache")),
        ("nv_locallow", "NVIDIA Compute/Per-App Cache", "NVIDIA", local_low.join("NVIDIA").join("PerDriverVersion").join("DXCache")),
        ("amd_dxcache", "AMD Adrenalin DxCache", "AMD", local.join("AMD").join("DxCache")),
        ("amd_dxccache", "AMD DxcCache", "AMD", local.join("AMD").join("DxcCache")),
        ("intel_shadercache", "Intel ShaderCache", "Intel", local.join("Intel").join("ShaderCache")),
    ]
}

pub fn scan_shader_caches() -> Vec<ShaderCacheTarget> {
    shader_cache_locations()
        .into_iter()
        .map(|(id, name, vendor, path)| {
            let exists = path.exists();
            let (bytes, file_count) = if exists { dir_stats(&path) } else { (0, 0) };
            ShaderCacheTarget {
                id: id.to_string(),
                name: name.to_string(),
                vendor: vendor.to_string(),
                path: path.display().to_string(),
                exists,
                bytes,
                file_count,
            }
        })
        .collect()
}

pub fn clean_shader_caches(target_ids: &[String], dry_run: bool) -> MaintenanceActionResult {
    clean_shader_caches_in(&shader_cache_locations(), target_ids, dry_run)
}

pub fn clean_shader_caches_in(
    locations: &[(&str, &str, &str, PathBuf)],
    target_ids: &[String],
    dry_run: bool,
) -> MaintenanceActionResult {
    let mut logs = Vec::new();
    let mut total_deleted = 0usize;
    let mut total_locked = 0usize;

    if target_ids.is_empty() {
        logs.push("No shader cache files detected to clean on this system.".to_string());
    }

    for (id, name, _, path) in locations {
        if !target_ids.iter().any(|t| t == id) {
            continue;
        }
        if !path.exists() {
            logs.push(format!("{}: not present on disk", name));
            continue;
        }
        if dry_run {
            let (bytes, files) = dir_stats(path);
            total_deleted += files;
            logs.push(format!(
                "[DRY-RUN] Would clean {} ({} files, {:.1} MB) at {}",
                name,
                files,
                bytes as f64 / (1024.0 * 1024.0),
                path.display()
            ));
        } else {
            let (del, lock) = clean_dir_contents(path);
            total_deleted += del;
            total_locked += lock;
            logs.push(format!(
                "Cleaned {}: {} files removed ({} in use/skipped)",
                name, del, lock
            ));
        }
    }

    MaintenanceActionResult {
        action_id: "clean_shader_caches".to_string(),
        dry_run,
        success: true,
        summary: if dry_run {
            format!("[DRY-RUN] Simulated cleaning {} cached shader files", total_deleted)
        } else {
            format!("Removed {} shader cache files ({} locked)", total_deleted, total_locked)
        },
        logs,
    }
}

fn format_output_snippet(stdout: &[u8], stderr: &[u8], max_chars: usize) -> String {
    let out_s = String::from_utf8_lossy(stdout).trim().to_string();
    let err_s = String::from_utf8_lossy(stderr).trim().to_string();
    let combined = match (out_s.is_empty(), err_s.is_empty()) {
        (false, false) => format!("{} | {}", out_s, err_s),
        (false, true) => out_s,
        (true, false) => err_s,
        (true, true) => String::new(),
    };
    combined.chars().take(max_chars).collect()
}

pub fn repair_commands(repair_id: &str) -> Option<Vec<(&'static str, Vec<&'static str>)>> {
    match repair_id {
        "sfc_dism" => Some(vec![
            ("dism.exe", vec!["/English", "/Online", "/Cleanup-Image", "/RestoreHealth"]),
            ("sfc.exe", vec!["/scannow"]),
        ]),
        "network_reset" => Some(vec![
            ("ipconfig.exe", vec!["/flushdns"]),
            ("netsh.exe", vec!["winsock", "reset"]),
            ("netsh.exe", vec!["int", "ip", "reset"]),
        ]),
        "wu_reset" => Some(vec![(
            "powershell.exe",
            vec![
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Stop-Service -Name wuauserv,bits -Force -ErrorAction SilentlyContinue; Start-Service -Name bits; Start-Service -Name wuauserv",
            ],
        )]),
        "ms_store_repair" => Some(vec![("wsreset.exe", vec![])]),
        "winget_reinstall" => Some(vec![(
            "powershell.exe",
            vec![
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe",
            ],
        )]),
        "winsxs_cleanup" => Some(vec![(
            "dism.exe",
            vec!["/English", "/Online", "/Cleanup-Image", "/StartComponentCleanup"],
        )]),
        "registry_daily_backup" => Some(vec![(
            "reg.exe",
            vec![
                "add",
                "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Configuration Manager",
                "/v",
                "EnablePeriodicBackup",
                "/t",
                "REG_DWORD",
                "/d",
                "1",
                "/f",
            ],
        )]),
        "hpet_cleanup" => Some(vec![
            ("bcdedit.exe", vec!["/deletevalue", "useplatformclock"]),
            ("bcdedit.exe", vec!["/deletevalue", "useplatformtick"]),
            ("bcdedit.exe", vec!["/deletevalue", "disabledynamictick"]),
        ]),
        "enable_ssd_trim" => Some(vec![(
            "fsutil.exe",
            vec!["behavior", "set", "DisableDeleteNotify", "0"],
        )]),
        _ => None,
    }
}

pub fn run_repair(repair_id: &str, dry_run: bool) -> MaintenanceActionResult {
    let Some(steps) = repair_commands(repair_id) else {
        return MaintenanceActionResult {
            action_id: repair_id.to_string(),
            dry_run,
            success: false,
            summary: format!("Unknown repair action: {}", repair_id),
            logs: Vec::new(),
        };
    };

    let mut logs = Vec::new();
    let mut all_ok = true;

    for (prog, args) in steps {
        let cmd_line = format!("{} {}", prog, args.join(" "));
        if dry_run {
            logs.push(format!("[DRY-RUN] {}", cmd_line));
        } else {
            match Command::new(prog)
                .args(&args)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                Ok(out) => {
                    let snippet = format_output_snippet(&out.stdout, &out.stderr, 240);
                    let low = snippet.to_ascii_lowercase();
                    let already_absent = repair_id == "hpet_cleanup"
                        && (low.contains("not found")
                            || low.contains("no se encontr")
                            || low.contains("no encuentra")
                            || low.contains("elemento especificado")
                            || low.contains("specified element"));
                    let ok = out.status.success() || already_absent;
                    if !ok {
                        all_ok = false;
                    }
                    logs.push(format!(
                        "{} -> exit {:?} {}",
                        cmd_line,
                        out.status.code(),
                        if already_absent {
                            "Already clean (not set in BCD)".to_string()
                        } else {
                            snippet
                        }
                    ));
                }
                Err(e) => {
                    all_ok = false;
                    logs.push(format!("{} -> error: {}", cmd_line, e));
                }
            }
        }
    }

    MaintenanceActionResult {
        action_id: repair_id.to_string(),
        dry_run,
        success: all_ok,
        summary: if dry_run {
            format!("[DRY-RUN] Simulated repair '{}'", repair_id)
        } else if all_ok {
            format!("Completed repair '{}'", repair_id)
        } else {
            format!("Repair '{}' finished with warnings (elevation may be required)", repair_id)
        },
        logs,
    }
}

pub fn feature_commands(
    feature_id: &str,
    enable: bool,
) -> Option<Vec<(&'static str, Vec<String>)>> {
    let action_flag = if enable { "/Enable-Feature" } else { "/Disable-Feature" };
    let dism_names: Vec<&'static str> = match feature_id {
        "netfx3" => vec!["NetFx3"],
        "hyper_v" => vec!["Microsoft-Hyper-V-All"],
        "sandbox" => vec!["Containers-DisposableClientVM"],
        "wsl2" => vec![
            "Microsoft-Windows-Subsystem-Linux",
            "VirtualMachinePlatform",
        ],
        "directplay" => vec!["DirectPlay"],
        "nfs" => vec!["ServicesForNFS-ClientOnly"],
        "legacy_f8_boot" => {
            let policy = if enable { "Legacy" } else { "Standard" };
            return Some(vec![(
                "bcdedit.exe",
                vec![
                    "/set".into(),
                    "{current}".into(),
                    "bootmenupolicy".into(),
                    policy.into(),
                ],
            )]);
        }
        "openssh_server" => {
            let cap_action = if enable {
                "/Add-Capability"
            } else {
                "/Remove-Capability"
            };
            return Some(vec![(
                "dism.exe",
                vec![
                    "/English".into(),
                    "/Online".into(),
                    cap_action.into(),
                    "/CapabilityName:OpenSSH.Server~~~~0.0.1.0".into(),
                    "/NoRestart".into(),
                ],
            )]);
        }
        _ => return None,
    };

    Some(
        dism_names
            .into_iter()
            .map(|feat| {
                let mut args = vec![
                    "/English".to_string(),
                    "/Online".to_string(),
                    action_flag.to_string(),
                    format!("/FeatureName:{}", feat),
                    "/NoRestart".to_string(),
                ];
                if enable {
                    args.push("/All".to_string());
                }
                ("dism.exe", args)
            })
            .collect(),
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsFeatureState {
    pub id: String,
    pub enabled: Option<bool>,
}

pub fn probe_windows_features() -> Vec<WindowsFeatureState> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    let key_exists = |path: &str| hklm.open_subkey(path).is_ok();
    let netfx3 = hklm
        .open_subkey("SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v3.5")
        .and_then(|k| k.get_value::<u32, _>("Install"))
        .map(|v| v == 1)
        .ok();
    let wsl = Some(key_exists("SYSTEM\\CurrentControlSet\\Services\\LxssManager"));
    let hyper_v = Some(key_exists("SYSTEM\\CurrentControlSet\\Services\\vmms"));
    let nfs = Some(key_exists("SYSTEM\\CurrentControlSet\\Services\\NfsClnt"));
    let openssh = Some(key_exists("SYSTEM\\CurrentControlSet\\Services\\sshd"));

    vec![
        WindowsFeatureState { id: "wsl2".into(), enabled: wsl },
        WindowsFeatureState { id: "sandbox".into(), enabled: None },
        WindowsFeatureState { id: "hyper_v".into(), enabled: hyper_v },
        WindowsFeatureState { id: "netfx3".into(), enabled: netfx3 },
        WindowsFeatureState { id: "directplay".into(), enabled: None },
        WindowsFeatureState { id: "nfs".into(), enabled: nfs },
        WindowsFeatureState { id: "legacy_f8_boot".into(), enabled: None },
        WindowsFeatureState { id: "openssh_server".into(), enabled: openssh },
    ]
}

pub fn toggle_windows_feature(
    feature_id: &str,
    enable: bool,
    dry_run: bool,
) -> MaintenanceActionResult {
    let Some(steps) = feature_commands(feature_id, enable) else {
        return MaintenanceActionResult {
            action_id: feature_id.to_string(),
            dry_run,
            success: false,
            summary: format!("Unknown Windows feature '{}'", feature_id),
            logs: Vec::new(),
        };
    };

    let mut logs = Vec::new();
    let mut all_ok = true;
    for (prog, args) in steps {
        let cmd_line = format!("{} {}", prog, args.join(" "));
        if dry_run {
            logs.push(format!("[DRY-RUN] {}", cmd_line));
            continue;
        }
        match Command::new(prog)
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) => {
                if !out.status.success() {
                    all_ok = false;
                }
                logs.push(format!(
                    "{} -> exit {:?} {}",
                    cmd_line,
                    out.status.code(),
                    format_output_snippet(&out.stdout, &out.stderr, 300)
                ));
            }
            Err(e) => {
                all_ok = false;
                logs.push(format!("{} -> {}", cmd_line, e));
            }
        }
    }

    MaintenanceActionResult {
        action_id: feature_id.to_string(),
        dry_run,
        success: all_ok,
        summary: if dry_run {
            format!("[DRY-RUN] Simulated feature '{}' ({})", feature_id, if enable { "ON" } else { "OFF" })
        } else if all_ok {
            format!("Feature '{}' updated ({})", feature_id, if enable { "ON" } else { "OFF" })
        } else {
            format!("Feature '{}' failed (Administrator privileges may be required)", feature_id)
        },
        logs,
    }
}

pub fn legacy_panel_command(panel_id: &str) -> Option<(&'static str, &'static str)> {
    match panel_id {
        "control" => Some(("control.exe", "")),
        "sound" => Some(("control.exe", "mmsys.cpl")),
        "power" => Some(("control.exe", "powercfg.cpl")),
        "mouse" => Some(("control.exe", "main.cpl")),
        "firewall" => Some(("control.exe", "firewall.cpl")),
        "system" => Some(("control.exe", "sysdm.cpl")),
        "network" => Some(("control.exe", "ncpa.cpl")),
        "programs" => Some(("control.exe", "appwiz.cpl")),
        "comp_mgmt" => Some(("mmc.exe", "compmgmt.msc")),
        "dev_mgmt" => Some(("mmc.exe", "devmgmt.msc")),
        "sys_restore" => Some(("rstrui.exe", "")),
        "task_sched" => Some(("mmc.exe", "taskschd.msc")),
        "services" => Some(("mmc.exe", "services.msc")),
        "event_viewer" => Some(("mmc.exe", "eventvwr.msc")),
        _ => None,
    }
}

pub fn open_legacy_panel(panel_id: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let (prog, arg) = legacy_panel_command(panel_id)
        .ok_or_else(|| format!("Panel '{}' is not in whitelist", panel_id))?;

    let prog_w: Vec<u16> = OsStr::new(prog).encode_wide().chain(std::iter::once(0)).collect();
    let arg_w: Vec<u16> = if arg.is_empty() {
        Vec::new()
    } else {
        OsStr::new(arg).encode_wide().chain(std::iter::once(0)).collect()
    };
    let params_ptr = if arg_w.is_empty() {
        PCWSTR::null()
    } else {
        PCWSTR(arg_w.as_ptr())
    };

    let res = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(prog_w.as_ptr()),
            params_ptr,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!(
            "Failed to open '{}' (ShellExecuteW code {})",
            prog, res.0 as isize
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemRestorePoint {
    pub sequence_number: u32,
    pub description: String,
    pub creation_time: String,
    pub restore_point_type: String,
}

pub fn list_restore_points() -> Result<Vec<SystemRestorePoint>, String> {
    let script = r#"
$pts = Get-ComputerRestorePoint -ErrorAction SilentlyContinue
if (-not $pts) { '[]'; exit 0 }
$out = foreach ($p in $pts) {
  [PSCustomObject]@{
    sequence_number = [uint32]$p.SequenceNumber
    description = [string]$p.Description
    creation_time = try { $p.ConvertToDateTime($p.CreationTime).ToString('yyyy-MM-dd HH:mm') } catch { [string]$p.CreationTime }
    restore_point_type = [string]$p.RestorePointType
  }
}
@($out) | ConvertTo-Json -Compress
"#;
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;

    if !out.status.success() {
        let msg = format_output_snippet(&out.stdout, &out.stderr, 240);
        return Err(if msg.is_empty() {
            format!("Get-ComputerRestorePoint failed with exit {:?}", out.status.code())
        } else {
            msg
        });
    }

    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() || raw == "[]" {
        return Ok(Vec::new());
    }
    if raw.starts_with('{') {
        let one: SystemRestorePoint = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        return Ok(vec![one]);
    }
    let mut items: Vec<SystemRestorePoint> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    items.sort_by_key(|p| std::cmp::Reverse(p.sequence_number));
    Ok(items)
}

pub fn create_restore_point(label: &str, dry_run: bool) -> MaintenanceActionResult {
    let clean = crate::executor::sanitize_restore_point_label(label);
    let desc = format!("WinUtility DB - {}", clean);
    if dry_run {
        return MaintenanceActionResult {
            action_id: "create_restore_point".into(),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Simulated System Restore Point '{}'", desc),
            logs: vec![format!(
                "[DRY-RUN] Checkpoint-Computer -Description '{}' -RestorePointType MODIFY_SETTINGS",
                desc
            )],
        };
    }

    match crate::win32_raii::create_restore_point_native(&desc) {
        Ok(seq) => MaintenanceActionResult {
            action_id: "create_restore_point".into(),
            dry_run: false,
            success: true,
            summary: format!("Created Restore Point '{}' (#{})", desc, seq),
            logs: vec![format!(
                "SRSetRestorePointW '{}' -> OK (sequence #{})",
                desc, seq
            )],
        },
        Err(err) => MaintenanceActionResult {
            action_id: "create_restore_point".into(),
            dry_run: false,
            success: false,
            summary: "Could not create Restore Point (requires Admin & System Protection enabled)".into(),
            logs: vec![err],
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsdTrimStatus {
    pub ntfs_trim_enabled: Option<bool>,
    pub refs_trim_enabled: Option<bool>,
    pub raw_output: String,
}

/// Parses `fsutil behavior query DisableDeleteNotify` output (0 = TRIM enabled, 1 = disabled).
pub fn parse_fsutil_trim_output(raw: &str) -> SsdTrimStatus {
    let mut ntfs = None;
    let mut refs = None;

    for line in raw.lines() {
        let up = line.to_ascii_uppercase();
        let val = line
            .split('=')
            .nth(1)
            .and_then(|rhs| rhs.split_whitespace().next())
            .and_then(|tok| tok.parse::<u32>().ok());
        if let Some(num) = val {
            if up.contains("NTFS") {
                ntfs = Some(num == 0);
            } else if up.contains("REFS") {
                refs = Some(num == 0);
            }
        }
    }

    SsdTrimStatus {
        ntfs_trim_enabled: ntfs,
        refs_trim_enabled: refs,
        raw_output: raw.trim().to_string(),
    }
}

pub fn probe_ssd_trim_status() -> SsdTrimStatus {
    match Command::new("fsutil.exe")
        .args(["behavior", "query", "DisableDeleteNotify"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) => {
            let txt = String::from_utf8_lossy(&out.stdout).to_string();
            parse_fsutil_trim_output(&txt)
        }
        Err(e) => SsdTrimStatus {
            ntfs_trim_enabled: None,
            refs_trim_enabled: None,
            raw_output: e.to_string(),
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BcdTimerStatus {
    pub use_platform_clock: Option<bool>,
    pub use_platform_tick: Option<bool>,
    pub disable_dynamic_tick: Option<bool>,
    pub hpet_forced: bool,
    pub requires_elevation: bool,
    pub raw_output: String,
}

fn parse_bcd_bool_token(raw_val: &str) -> Option<bool> {
    let clean = raw_val
        .trim()
        .to_ascii_lowercase()
        .replace(['\u{fffd}', 'í'], "i");
    match clean.as_str() {
        "yes" | "true" | "si" | "1" | "on" => Some(true),
        "no" | "false" | "0" | "off" => Some(false),
        _ => None,
    }
}

/// Parses `bcdedit /enum {current}` output in English or Spanish for timer/HPET overrides.
pub fn parse_bcdedit_timer_output(raw: &str) -> BcdTimerStatus {
    let mut use_platform_clock = None;
    let mut use_platform_tick = None;
    let mut disable_dynamic_tick = None;

    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(val) = parts.next() else {
            continue;
        };
        let parsed = parse_bcd_bool_token(val);
        if key.eq_ignore_ascii_case("useplatformclock") {
            use_platform_clock = parsed;
        } else if key.eq_ignore_ascii_case("useplatformtick") {
            use_platform_tick = parsed;
        } else if key.eq_ignore_ascii_case("disabledynamictick") {
            disable_dynamic_tick = parsed;
        }
    }

    let hpet_forced = use_platform_clock == Some(true)
        || use_platform_tick == Some(true)
        || disable_dynamic_tick == Some(true);

    BcdTimerStatus {
        use_platform_clock,
        use_platform_tick,
        disable_dynamic_tick,
        hpet_forced,
        requires_elevation: false,
        raw_output: raw.trim().to_string(),
    }
}

pub fn probe_bcd_timer_status() -> BcdTimerStatus {
    match Command::new("bcdedit.exe")
        .args(["/enum", "{current}"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) if out.status.success() => {
            let txt = String::from_utf8_lossy(&out.stdout).to_string();
            parse_bcdedit_timer_output(&txt)
        }
        Ok(out) => {
            let msg = format_output_snippet(&out.stdout, &out.stderr, 240);
            BcdTimerStatus {
                use_platform_clock: None,
                use_platform_tick: None,
                disable_dynamic_tick: None,
                hpet_forced: false,
                requires_elevation: true,
                raw_output: msg,
            }
        }
        Err(e) => BcdTimerStatus {
            use_platform_clock: None,
            use_platform_tick: None,
            disable_dynamic_tick: None,
            hpet_forced: false,
            requires_elevation: false,
            raw_output: e.to_string(),
        },
    }
}

fn has_disallowed_shell_chars(s: &str) -> bool {
    s.chars().any(|c| {
        c == '\0'
            || c.is_control()
            || matches!(
                c,
                '\'' | '"'
                    | '`'
                    | '$'
                    | ';'
                    | '|'
                    | '&'
                    | '<'
                    | '>'
                    | '\u{2018}'..='\u{201B}'
                    | '\u{201C}'..='\u{201F}'
                    | '\u{FF07}'
                    | '\u{FF02}'
            )
    })
}

/// Validates a folder before allowing it as a safe Windows Defender exclusion (game library folders only).
pub fn validate_defender_exclusion_folder(folder: &str) -> Result<String, String> {
    let trimmed = folder.trim().trim_end_matches(['\\', '/']);
    if trimmed.is_empty() || trimmed.len() > 260 {
        return Err("Folder path cannot be empty or exceed 260 characters.".into());
    }
    if has_disallowed_shell_chars(trimmed) {
        return Err("Folder path contains unsafe or disallowed characters.".into());
    }
    if trimmed.contains("..") {
        return Err("Path traversal ('..') is not allowed.".into());
    }

    let normalized = trimmed.replace('/', "\\");
    let b = normalized.as_bytes();
    let valid_drive_sub =
        b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    if !valid_drive_sub {
        return Err("Expected an absolute drive subfolder path (e.g. D:\\SteamLibrary).".into());
    }

    let low = normalized.to_ascii_lowercase();
    let blocked_exact = [
        r"c:\windows",
        r"c:\program files",
        r"c:\program files (x86)",
        r"c:\users",
        r"c:\programdata",
    ];
    if blocked_exact.contains(&low.as_str())
        || low.starts_with(r"c:\windows\")
        || low.contains(r"\desktop")
        || low.contains(r"\downloads")
        || low.contains(r"\documents")
        || low.ends_with(r"\temp")
        || low.contains(r"\temp\")
        || low.contains(r"\appdata\local\temp")
    {
        return Err("Unsafe system, user-document, or temp directory rejected by Defender guardrail.".into());
    }

    Ok(normalized)
}

pub fn list_defender_exclusions() -> Result<Vec<String>, String> {
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$p = (Get-MpPreference -ErrorAction SilentlyContinue).ExclusionPath; if ($p) { @($p) | ConvertTo-Json -Compress } else { '[]' }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;

    if !out.status.success() {
        return Ok(Vec::new());
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() || raw == "[]" {
        return Ok(Vec::new());
    }
    if raw.starts_with('"') {
        let single: String = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        return Ok(vec![single]);
    }
    serde_json::from_str::<Vec<String>>(&raw).map_err(|e| e.to_string())
}

pub fn sanitize_defender_removal_path(folder: &str) -> Result<String, String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() || trimmed.len() > 260 {
        return Err("Folder path cannot be empty or exceed 260 characters.".into());
    }
    if has_disallowed_shell_chars(trimmed) {
        return Err("Folder path contains unsafe or disallowed characters.".into());
    }
    Ok(trimmed.replace('/', "\\"))
}

pub fn manage_defender_exclusion(
    folder: &str,
    add: bool,
    dry_run: bool,
) -> MaintenanceActionResult {
    let validated = if add {
        validate_defender_exclusion_folder(folder)
    } else {
        sanitize_defender_removal_path(folder)
    };
    let clean = match validated {
        Ok(c) => c,
        Err(reason) => {
            return MaintenanceActionResult {
                action_id: "defender_exclusion".into(),
                dry_run,
                success: false,
                summary: reason.clone(),
                logs: vec![reason],
            };
        }
    };

    let cmdlet = if add {
        "Add-MpPreference"
    } else {
        "Remove-MpPreference"
    };
    if dry_run {
        return MaintenanceActionResult {
            action_id: "defender_exclusion".into(),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] {} -ExclusionPath '{}'", cmdlet, clean),
            logs: vec![format!(
                "[DRY-RUN] {} -ExclusionPath '{}' (Windows Defender stays ACTIVE)",
                cmdlet, clean
            )],
        };
    }

    let script = if add {
        "Add-MpPreference -ExclusionPath $env:WINUTILITY_EXCLUSION_PATH"
    } else {
        "Remove-MpPreference -ExclusionPath $env:WINUTILITY_EXCLUSION_PATH"
    };
    match Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("WINUTILITY_EXCLUSION_PATH", &clean)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) if out.status.success() => MaintenanceActionResult {
            action_id: "defender_exclusion".into(),
            dry_run: false,
            success: true,
            summary: format!("{} '{}' -> OK", cmdlet, clean),
            logs: vec![format!("{} -ExclusionPath '{}' -> OK", cmdlet, clean)],
        },
        Ok(out) => {
            let msg = format_output_snippet(&out.stdout, &out.stderr, 240);
            MaintenanceActionResult {
                action_id: "defender_exclusion".into(),
                dry_run: false,
                success: false,
                summary: format!("{} failed (Administrator privileges may be required)", cmdlet),
                logs: vec![msg],
            }
        }
        Err(e) => MaintenanceActionResult {
            action_id: "defender_exclusion".into(),
            dry_run: false,
            success: false,
            summary: e.to_string(),
            logs: vec![e.to_string()],
        },
    }
}
