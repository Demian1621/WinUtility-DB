use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
    if !path.exists() {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut count = 0usize;
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (b, c) = dir_stats(&p);
            bytes += b;
            count += c;
        } else if let Ok(meta) = entry.metadata() {
            bytes += meta.len();
            count += 1;
        }
    }
    (bytes, count)
}

fn clean_dir_contents(path: &Path) -> (usize, usize) {
    if !path.exists() {
        return (0, 0);
    }
    let mut deleted = 0usize;
    let mut locked = 0usize;
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (d, l) = clean_dir_contents(&p);
            deleted += d;
            locked += l;
            let _ = std::fs::remove_dir(&p);
        } else if std::fs::remove_file(&p).is_ok() {
            deleted += 1;
        } else {
            locked += 1;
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

fn repair_commands(repair_id: &str) -> Option<Vec<(&'static str, Vec<&'static str>)>> {
    match repair_id {
        "sfc_dism" => Some(vec![
            ("dism.exe", vec!["/Online", "/Cleanup-Image", "/RestoreHealth"]),
            ("sfc.exe", vec!["/scannow"]),
        ]),
        "network_reset" => Some(vec![
            ("ipconfig.exe", vec!["/flushdns"]),
            ("netsh.exe", vec!["winsock", "reset"]),
            ("netsh.exe", vec!["int", "ip", "reset"]),
        ]),
        "wu_reset" => Some(vec![
            ("net.exe", vec!["stop", "wuauserv"]),
            ("net.exe", vec!["stop", "bits"]),
            ("net.exe", vec!["start", "bits"]),
            ("net.exe", vec!["start", "wuauserv"]),
        ]),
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
            vec!["/Online", "/Cleanup-Image", "/StartComponentCleanup"],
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
                    let ok = out.status.success();
                    if !ok {
                        all_ok = false;
                    }
                    logs.push(format!(
                        "{} -> exit {:?} {}",
                        cmd_line,
                        out.status.code(),
                        String::from_utf8_lossy(&out.stdout)
                            .chars()
                            .take(200)
                            .collect::<String>()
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

fn feature_command(feature_id: &str, enable: bool) -> Option<(&'static str, Vec<&'static str>)> {
    let action_flag = if enable { "/Enable-Feature" } else { "/Disable-Feature" };
    let dism_feature = match feature_id {
        "netfx3" => "NetFx3",
        "hyper_v" => "Microsoft-Hyper-V-All",
        "sandbox" => "Containers-DisposableClientVM",
        "wsl2" => "Microsoft-Windows-Subsystem-Linux",
        "directplay" => "DirectPlay",
        "nfs" => "ServicesForNFS-ClientOnly",
        "legacy_f8_boot" => {
            let policy = if enable { "Legacy" } else { "Standard" };
            return Some(("bcdedit.exe", vec!["/set", "{default}", "bootmenupolicy", policy]));
        }
        _ => return None,
    };

    let mut args = vec!["/Online", action_flag, "/FeatureName", dism_feature, "/NoRestart"];
    if enable {
        args.push("/All");
    }
    Some(("dism.exe", args))
}

pub fn toggle_windows_feature(
    feature_id: &str,
    enable: bool,
    dry_run: bool,
) -> MaintenanceActionResult {
    let Some((prog, args)) = feature_command(feature_id, enable) else {
        return MaintenanceActionResult {
            action_id: feature_id.to_string(),
            dry_run,
            success: false,
            summary: format!("Unknown Windows feature '{}'", feature_id),
            logs: Vec::new(),
        };
    };

    let cmd_line = format!("{} {}", prog, args.join(" "));
    if dry_run {
        return MaintenanceActionResult {
            action_id: feature_id.to_string(),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] {}", cmd_line),
            logs: vec![format!("[DRY-RUN] {}", cmd_line)],
        };
    }

    match Command::new(prog)
        .args(&args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) => MaintenanceActionResult {
            action_id: feature_id.to_string(),
            dry_run: false,
            success: out.status.success(),
            summary: format!("{} -> exit {:?}", cmd_line, out.status.code()),
            logs: vec![String::from_utf8_lossy(&out.stdout).chars().take(400).collect()],
        },
        Err(e) => MaintenanceActionResult {
            action_id: feature_id.to_string(),
            dry_run: false,
            success: false,
            summary: e.to_string(),
            logs: vec![e.to_string()],
        },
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
    let (prog, arg) = legacy_panel_command(panel_id)
        .ok_or_else(|| format!("Panel '{}' is not in whitelist", panel_id))?;
    let mut cmd = Command::new(prog);
    if !arg.is_empty() {
        cmd.arg(arg);
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}
