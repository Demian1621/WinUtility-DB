use crate::maintenance::MaintenanceActionResult;
use crate::snapshot::atomic_write_string;
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BLOCK_START: &str = "# >>> WinUtility DB Managed Blocklist >>>";
const BLOCK_END: &str = "# <<< WinUtility DB Managed Blocklist <<<";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostsProfileInfo {
    pub id: String,
    pub name_es: String,
    pub name_en: String,
    pub desc_es: String,
    pub desc_en: String,
    pub domain_count: usize,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostsBlockerStatus {
    pub hosts_path: String,
    pub backup_exists: bool,
    pub active_profiles: Vec<String>,
    pub blocked_domain_count: usize,
    pub profiles: Vec<HostsProfileInfo>,
}

struct HostsProfileDef {
    id: &'static str,
    name_es: &'static str,
    name_en: &'static str,
    desc_es: &'static str,
    desc_en: &'static str,
    domains: &'static [&'static str],
}

// Curated zero-breakage domains: NEVER block Windows Update, Xbox Live, Store, or CDN auth endpoints.
const HOSTS_PROFILES: &[HostsProfileDef] = &[
    HostsProfileDef {
        id: "ms_telemetry",
        name_es: "Telemetría Microsoft & Diagnóstico",
        name_en: "Microsoft Telemetry & Diagnostics",
        desc_es: "Bloquea endpoints vortex/telemetry/watson usados para subir diagnósticos sin afectar Windows Update ni Microsoft Store.",
        desc_en: "Blocks vortex/telemetry/watson diagnostic endpoints without breaking Windows Update or Microsoft Store.",
        domains: &[
            "vortex.data.microsoft.com",
            "vortex-win.data.microsoft.com",
            "telecommand.telemetry.microsoft.com",
            "oca.telemetry.microsoft.com",
            "sqm.telemetry.microsoft.com",
            "watson.telemetry.microsoft.com",
            "watson.microsoft.com",
            "redir.metaservices.microsoft.com",
            "choice.telemetry.microsoft.com",
            "df.telemetry.microsoft.com",
            "wes.df.telemetry.microsoft.com",
            "telemetry.microsoft.com",
            "telemetry.appex.bing.net",
            "telemetry.urs.microsoft.com",
            "settings-win.data.microsoft.com",
            "v10.events.data.microsoft.com",
            "v20.events.data.microsoft.com",
            "self.events.data.microsoft.com",
            "umwatsonc.events.data.microsoft.com",
            "ceuswatcab01.blob.core.windows.net",
            "ceuswatcab02.blob.core.windows.net",
            "eaus2watcab01.blob.core.windows.net",
            "eaus2watcab02.blob.core.windows.net",
        ],
    },
    HostsProfileDef {
        id: "gpu_telemetry",
        name_es: "Telemetría NVIDIA & Drivers GPU",
        name_en: "NVIDIA & GPU Driver Telemetry",
        desc_es: "Bloquea eventos y telemetría de GeForce Experience / NVIDIA App sin impedir la descarga de drivers.",
        desc_en: "Blocks GeForce Experience / NVIDIA App analytics without blocking driver downloads.",
        domains: &[
            "events.gfe.nvidia.com",
            "telemetry.gfe.nvidia.com",
            "gfwsl.geforce.com",
            "ota-downloads.nvidia.com",
            "metrics.nvidia.com",
        ],
    },
    HostsProfileDef {
        id: "windows_ads",
        name_es: "Publicidad Spotlight, Widgets y MSN",
        name_en: "Spotlight, Widgets & MSN Ads",
        desc_es: "Bloquea tarjetas promocionales de Windows Spotlight, Lock Screen y feeds de MSN/Edge sin tocar la navegación.",
        desc_en: "Blocks Windows Spotlight promo cards, Lock Screen suggestions and MSN ad feeds.",
        domains: &[
            "arc.msn.com",
            "ris.api.iris.microsoft.com",
            "api.msn.com",
            "ads.msn.com",
            "adnexus.net",
            "ads1.msads.net",
            "a.ads1.msn.com",
            "a.ads2.msn.com",
            "otf.msn.com",
            "c.msn.com",
        ],
    },
];

pub fn system_hosts_path() -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    PathBuf::from(root)
        .join("System32")
        .join("drivers")
        .join("etc")
        .join("hosts")
}

pub fn parse_active_profiles_from_hosts(content: &str) -> Vec<String> {
    let mut in_block = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == BLOCK_START {
            in_block = true;
            continue;
        }
        if trimmed == BLOCK_END {
            break;
        }
        if in_block {
            if let Some(rest) = trimmed.strip_prefix("# profiles:") {
                return rest
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && HOSTS_PROFILES.iter().any(|p| p.id == s))
                    .collect();
            }
        }
    }
    Vec::new()
}

pub fn strip_managed_hosts_block(existing: &str) -> String {
    let mut kept = Vec::new();
    let mut skipping = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed == BLOCK_START {
            skipping = true;
            continue;
        }
        if trimmed == BLOCK_END {
            skipping = false;
            continue;
        }
        if !skipping {
            kept.push(line);
        }
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    if kept.is_empty() {
        String::new()
    } else {
        format!("{}\r\n", kept.join("\r\n"))
    }
}

pub fn merge_hosts_content(existing: &str, profile_ids: &[String]) -> Result<(String, usize), String> {
    let mut valid_ids = Vec::new();
    for pid in profile_ids {
        let trimmed = pid.trim();
        if !HOSTS_PROFILES.iter().any(|p| p.id == trimmed) {
            return Err(format!("Unknown hosts blocklist profile '{}'", pid));
        }
        if !valid_ids.iter().any(|v: &String| v == trimmed) {
            valid_ids.push(trimmed.to_string());
        }
    }

    let base = strip_managed_hosts_block(existing);
    if valid_ids.is_empty() {
        return Ok((base, 0));
    }

    let mut domains = Vec::new();
    for pid in &valid_ids {
        if let Some(def) = HOSTS_PROFILES.iter().find(|p| p.id == pid) {
            for d in def.domains {
                if !domains.contains(d) {
                    domains.push(*d);
                }
            }
        }
    }

    let mut block_lines = Vec::new();
    block_lines.push(BLOCK_START.to_string());
    block_lines.push(format!("# profiles: {}", valid_ids.join(",")));
    for d in &domains {
        block_lines.push(format!("0.0.0.0 {}", d));
    }
    block_lines.push(BLOCK_END.to_string());

    let combined = if base.is_empty() {
        format!("{}\r\n", block_lines.join("\r\n"))
    } else {
        format!("{}\r\n{}\r\n", base, block_lines.join("\r\n"))
    };

    Ok((combined, domains.len()))
}

pub fn get_hosts_blocker_status(backup_dir: &Path) -> HostsBlockerStatus {
    let hosts_path = system_hosts_path();
    let content = std::fs::read_to_string(&hosts_path).unwrap_or_default();
    let active_profiles = parse_active_profiles_from_hosts(&content);
    let blocked_domain_count: usize = HOSTS_PROFILES
        .iter()
        .filter(|p| active_profiles.iter().any(|a| a == p.id))
        .map(|p| p.domains.len())
        .sum();
    let backup_exists = backup_dir.join("hosts.orig.bak").exists();

    let profiles = HOSTS_PROFILES
        .iter()
        .map(|p| HostsProfileInfo {
            id: p.id.to_string(),
            name_es: p.name_es.to_string(),
            name_en: p.name_en.to_string(),
            desc_es: p.desc_es.to_string(),
            desc_en: p.desc_en.to_string(),
            domain_count: p.domains.len(),
            active: active_profiles.iter().any(|a| a == p.id),
        })
        .collect();

    HostsBlockerStatus {
        hosts_path: hosts_path.display().to_string(),
        backup_exists,
        active_profiles,
        blocked_domain_count,
        profiles,
    }
}

fn flush_dns_cache() {
    let _ = Command::new("ipconfig.exe")
        .arg("/flushdns")
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

pub fn apply_hosts_profiles(
    profile_ids: &[String],
    dry_run: bool,
    backup_dir: &Path,
) -> Result<MaintenanceActionResult, String> {
    let hosts_path = system_hosts_path();
    let current = std::fs::read_to_string(&hosts_path).unwrap_or_default();
    let (new_content, domain_count) = merge_hosts_content(&current, profile_ids)?;

    if dry_run {
        return Ok(MaintenanceActionResult {
            action_id: "hosts_blocker_apply".into(),
            dry_run: true,
            success: true,
            summary: format!(
                "[DRY-RUN] Would configure {} telemetry domains in hosts ({} profiles)",
                domain_count,
                profile_ids.len()
            ),
            logs: vec![format!(
                "[DRY-RUN] Target: {} | Profiles: {:?}",
                hosts_path.display(),
                profile_ids
            )],
        });
    }

    let orig_backup = backup_dir.join("hosts.orig.bak");
    if !orig_backup.exists() {
        atomic_write_string(&orig_backup, &strip_managed_hosts_block(&current))
            .map_err(|e| format!("Failed saving original hosts backup: {}", e))?;
    }

    std::fs::write(&hosts_path, new_content.as_bytes()).map_err(|e| {
        format!(
            "Failed writing {} (Run as Administrator or check antivirus lock on hosts): {}",
            hosts_path.display(),
            e
        )
    })?;
    flush_dns_cache();

    Ok(MaintenanceActionResult {
        action_id: "hosts_blocker_apply".into(),
        dry_run: false,
        success: true,
        summary: format!(
            "Hosts blocker updated: {} telemetry domains blocked across {} profiles",
            domain_count,
            profile_ids.len()
        ),
        logs: vec![
            format!("Updated {}", hosts_path.display()),
            "Flushed Windows DNS resolver cache (ipconfig /flushdns)".into(),
        ],
    })
}

pub fn restore_original_hosts(
    dry_run: bool,
    backup_dir: &Path,
) -> Result<MaintenanceActionResult, String> {
    let hosts_path = system_hosts_path();
    let orig_backup = backup_dir.join("hosts.orig.bak");

    if dry_run {
        return Ok(MaintenanceActionResult {
            action_id: "hosts_blocker_restore".into(),
            dry_run: true,
            success: true,
            summary: "[DRY-RUN] Would remove WinUtility DB blocklist from hosts".into(),
            logs: vec![format!("[DRY-RUN] Target: {}", hosts_path.display())],
        });
    }

    let restored_content = if orig_backup.exists() {
        std::fs::read_to_string(&orig_backup)
            .map_err(|e| format!("Failed reading hosts backup: {}", e))?
    } else {
        let cur = std::fs::read_to_string(&hosts_path).unwrap_or_default();
        strip_managed_hosts_block(&cur)
    };

    std::fs::write(&hosts_path, restored_content.as_bytes()).map_err(|e| {
        format!(
            "Failed restoring {} (Run as Administrator): {}",
            hosts_path.display(),
            e
        )
    })?;
    flush_dns_cache();

    Ok(MaintenanceActionResult {
        action_id: "hosts_blocker_restore".into(),
        dry_run: false,
        success: true,
        summary: "Restored original Windows hosts file (WinUtility DB blocklist removed)".into(),
        logs: vec![format!("Restored {}", hosts_path.display())],
    })
}
