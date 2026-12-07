use crate::maintenance::MaintenanceActionResult;
use crate::snapshot::atomic_write_string;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicAdvancedProp {
    pub keyword: String,
    pub display_name: String,
    pub display_value: String,
    pub registry_value: String,
    pub recommended_value: String,
    pub recommended_label: String,
    pub is_optimal: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicHardwareAdapter {
    pub name: String,
    pub interface_description: String,
    pub link_speed: String,
    pub status: String,
    pub properties: Vec<NicAdvancedProp>,
    pub has_backup: bool,
}

type NicBackupMap = HashMap<String, HashMap<String, String>>;

fn recommended_for_keyword(keyword: &str) -> Option<(&'static str, &'static str)> {
    match keyword {
        "*EEE" | "EEELinkAdvertisement" | "EnergyEfficientEthernet" | "GreenEthernet" => {
            Some(("0", "Disabled (Zero EEE sleep latency)"))
        }
        "*InterruptModeration" => Some(("0", "Disabled (Minimal packet latency)")),
        "*FlowControl" => Some(("0", "Disabled (Prevents pause frames)")),
        "PowerSavingMode" | "EnablePME" => Some(("0", "Disabled")),
        "*RSS" => Some(("1", "Enabled (Multi-core packet distribution)")),
        _ => None,
    }
}

fn load_nic_backups(backup_dir: &Path) -> NicBackupMap {
    let path = backup_dir.join("nic_hw_backups.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<NicBackupMap>(&raw).ok())
        .unwrap_or_default()
}

fn save_nic_backups(backup_dir: &Path, map: &NicBackupMap) -> Result<(), String> {
    let path = backup_dir.join("nic_hw_backups.json");
    let raw = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    atomic_write_string(&path, &raw).map_err(|e| e.to_string())
}

pub fn list_nic_hardware_adapters(backup_dir: &Path) -> Vec<NicHardwareAdapter> {
    let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$wanted = @('*EEE','EEELinkAdvertisement','EnergyEfficientEthernet','*InterruptModeration','*FlowControl','GreenEthernet','*RSS','PowerSavingMode','EnablePME')
$out = @()
try {
    $adapters = @(Get-NetAdapter -Physical -ErrorAction Stop | Where-Object { $_.Status -eq 'Up' })
    foreach ($a in $adapters) {
        $props = @()
        try {
            $adv = Get-NetAdapterAdvancedProperty -Name $a.Name -ErrorAction Stop | Where-Object { $wanted -contains $_.RegistryKeyword }
            foreach ($p in @($adv)) {
                $rv = if ($p.RegistryValue -is [array]) { [string]$p.RegistryValue[0] } else { [string]$p.RegistryValue }
                $props += [PSCustomObject]@{
                    keyword = [string]$p.RegistryKeyword
                    display_name = [string]$p.DisplayName
                    display_value = [string]$p.DisplayValue
                    registry_value = $rv
                }
            }
        } catch {}
        $out += [PSCustomObject]@{
            name = [string]$a.Name
            interface_description = [string]$a.InterfaceDescription
            link_speed = [string]$a.LinkSpeed
            status = [string]$a.Status
            properties = @($props)
        }
    }
} catch {}
@($out) | ConvertTo-Json -Depth 5 -Compress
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

    let backups = load_nic_backups(backup_dir);
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let rows: Vec<&Value> = match &val {
        Value::Array(arr) => arr.iter().collect(),
        obj @ Value::Object(_) => vec![obj],
        _ => Vec::new(),
    };

    let mut adapters = Vec::new();
    for r in rows {
        let name = r
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let mut properties = Vec::new();
        let prop_vals: Vec<&Value> = match r.get("properties") {
            Some(Value::Array(arr)) => arr.iter().collect(),
            Some(obj @ Value::Object(_)) => vec![obj],
            _ => Vec::new(),
        };
        for p in prop_vals {
            let keyword = p
                .get("keyword")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let Some((rec_val, rec_label)) = recommended_for_keyword(&keyword) else {
                continue;
            };
            let registry_value = p
                .get("registry_value")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let is_optimal = registry_value == rec_val;
            properties.push(NicAdvancedProp {
                keyword,
                display_name: p
                    .get("display_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                display_value: p
                    .get("display_value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                registry_value,
                recommended_value: rec_val.to_string(),
                recommended_label: rec_label.to_string(),
                is_optimal,
            });
        }

        adapters.push(NicHardwareAdapter {
            has_backup: backups.contains_key(&name),
            name,
            interface_description: r
                .get("interface_description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            link_speed: r
                .get("link_speed")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            status: r
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            properties,
        });
    }

    adapters
}

fn escape_ps_single_quoted(s: &str) -> String {
    s.replace('\'', "''")
}

pub fn apply_nic_low_latency_preset(
    adapter_name: &str,
    dry_run: bool,
    backup_dir: &Path,
) -> Result<MaintenanceActionResult, String> {
    let adapters = list_nic_hardware_adapters(backup_dir);
    let adapter = adapters
        .into_iter()
        .find(|a| a.name == adapter_name)
        .ok_or_else(|| format!("Physical active adapter '{}' was not found.", adapter_name))?;

    let to_change: Vec<&NicAdvancedProp> = adapter
        .properties
        .iter()
        .filter(|p| !p.is_optimal && recommended_for_keyword(&p.keyword).is_some())
        .collect();

    if to_change.is_empty() {
        return Ok(MaintenanceActionResult {
            action_id: "nic_low_latency".into(),
            dry_run,
            success: true,
            summary: format!("Adapter '{}' already uses optimal low-latency settings.", adapter.name),
            logs: vec!["No changes needed.".into()],
        });
    }

    if dry_run {
        let logs = to_change
            .iter()
            .map(|p| {
                format!(
                    "[DRY-RUN] {} ({}) : {} -> {}",
                    p.display_name, p.keyword, p.registry_value, p.recommended_value
                )
            })
            .collect();
        return Ok(MaintenanceActionResult {
            action_id: "nic_low_latency".into(),
            dry_run: true,
            success: true,
            summary: format!(
                "[DRY-RUN] Would optimize {} NIC hardware properties on '{}'",
                to_change.len(),
                adapter.name
            ),
            logs,
        });
    }

    let mut backups = load_nic_backups(backup_dir);
    backups.entry(adapter.name.clone()).or_insert_with(|| {
        adapter
            .properties
            .iter()
            .map(|p| (p.keyword.clone(), p.registry_value.clone()))
            .collect()
    });
    save_nic_backups(backup_dir, &backups)?;

    let safe_name = escape_ps_single_quoted(&adapter.name);
    let mut ps_cmds = Vec::new();
    let mut logs = Vec::new();
    for p in &to_change {
        let Some((rec_val, _)) = recommended_for_keyword(&p.keyword) else {
            continue;
        };
        let safe_kw = escape_ps_single_quoted(&p.keyword);
        let safe_val = escape_ps_single_quoted(rec_val);
        ps_cmds.push(format!(
            "Set-NetAdapterAdvancedProperty -Name '{}' -RegistryKeyword '{}' -RegistryValue '{}' -NoRestart -ErrorAction Stop",
            safe_name, safe_kw, safe_val
        ));
        logs.push(format!(
            "{} ({}) : {} -> {}",
            p.display_name, p.keyword, p.registry_value, rec_val
        ));
    }
    ps_cmds.push(format!(
        "Restart-NetAdapter -Name '{}' -ErrorAction SilentlyContinue",
        safe_name
    ));

    let script = ps_cmds.join("; ");
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed executing PowerShell NIC update: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!(
            "Failed applying NIC properties (Administrator privileges required): {}",
            err
        ));
    }

    Ok(MaintenanceActionResult {
        action_id: "nic_low_latency".into(),
        dry_run: false,
        success: true,
        summary: format!(
            "Optimized {} low-latency properties on '{}'",
            to_change.len(),
            adapter.name
        ),
        logs,
    })
}

pub fn restore_nic_defaults(
    adapter_name: &str,
    dry_run: bool,
    backup_dir: &Path,
) -> Result<MaintenanceActionResult, String> {
    let backups = load_nic_backups(backup_dir);
    let saved = backups
        .get(adapter_name)
        .ok_or_else(|| format!("No saved hardware NIC backup found for '{}'.", adapter_name))?;

    let adapters = list_nic_hardware_adapters(backup_dir);
    let adapter = adapters
        .into_iter()
        .find(|a| a.name == adapter_name)
        .ok_or_else(|| format!("Physical active adapter '{}' was not found.", adapter_name))?;

    if dry_run {
        let logs = saved
            .iter()
            .filter(|(k, _)| recommended_for_keyword(k).is_some())
            .map(|(k, v)| format!("[DRY-RUN] Restore {} = {}", k, v))
            .collect();
        return Ok(MaintenanceActionResult {
            action_id: "nic_restore_defaults".into(),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Would restore saved NIC settings for '{}'", adapter.name),
            logs,
        });
    }

    let safe_name = escape_ps_single_quoted(&adapter.name);
    let mut ps_cmds = Vec::new();
    let mut logs = Vec::new();
    for (kw, val) in saved {
        if recommended_for_keyword(kw).is_none() {
            continue;
        }
        if !val.chars().all(|c| c.is_ascii_alphanumeric()) || val.is_empty() {
            continue;
        }
        ps_cmds.push(format!(
            "Set-NetAdapterAdvancedProperty -Name '{}' -RegistryKeyword '{}' -RegistryValue '{}' -NoRestart -ErrorAction SilentlyContinue",
            safe_name,
            escape_ps_single_quoted(kw),
            escape_ps_single_quoted(val)
        ));
        logs.push(format!("Restored {} = {}", kw, val));
    }
    ps_cmds.push(format!(
        "Restart-NetAdapter -Name '{}' -ErrorAction SilentlyContinue",
        safe_name
    ));

    let script = ps_cmds.join("; ");
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed restoring NIC settings: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Failed restoring NIC settings: {}", err));
    }

    Ok(MaintenanceActionResult {
        action_id: "nic_restore_defaults".into(),
        dry_run: false,
        success: true,
        summary: format!("Restored original NIC hardware values for '{}'", adapter.name),
        logs,
    })
}
