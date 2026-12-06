use crate::maintenance::MaintenanceActionResult;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_BINARY};
use winreg::{RegKey, RegValue};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub scope: String,
    pub run_subkey: String,
    pub approved_subkey: String,
    pub enabled: bool,
    pub protected: bool,
    pub publisher_hint: String,
}

const PROTECTED_STARTUP_TOKENS: &[&str] = &[
    "securityhealth",
    "windowsdefender",
    "msascuil",
    "ctfmon",
    "realtek hd audio",
    "rtkauduservice",
];

fn scope_paths(scope: &str) -> Option<(winreg::HKEY, &'static str, &'static str)> {
    match scope {
        "hkcu" => Some((
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
        )),
        "hklm" => Some((
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
        )),
        "hklm_wow64" => Some((
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
        )),
        _ => None,
    }
}

/// Decodes Windows `StartupApproved\Run` binary state:
/// missing/empty or even first byte (`0x02`, `0x04`) means enabled; odd (`0x03`, `0x05`) means disabled.
pub fn parse_startup_approved_enabled(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    bytes[0].is_multiple_of(2)
}

/// Builds a 12-byte `REG_BINARY` blob compatible with Windows Task Manager `StartupApproved`.
pub fn build_startup_approved_bytes(enable: bool) -> Vec<u8> {
    if enable {
        vec![0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
    } else {
        let unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // Windows FILETIME epoch offset (1601-01-01 to 1970-01-01) in 100ns ticks
        let filetime = unix_secs.saturating_add(11_644_473_600).saturating_mul(10_000_000);
        let mut buf = Vec::with_capacity(12);
        buf.extend_from_slice(&[0x03, 0x00, 0x00, 0x00]);
        buf.extend_from_slice(&filetime.to_le_bytes());
        buf
    }
}

/// Protects essential OS security/IME startup entries from accidental disablement.
pub fn is_protected_startup_name(name: &str, command: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let c = command.to_ascii_lowercase();
    PROTECTED_STARTUP_TOKENS
        .iter()
        .any(|tok| n.contains(tok) || c.contains(tok))
}

fn extract_publisher_hint(command: &str) -> String {
    let trimmed = command.trim();
    let exe_part = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(trimmed)
    } else {
        trimmed.split_whitespace().next().unwrap_or(trimmed)
    };
    let clean = exe_part.trim().replace('/', "\\");
    let lower = clean.to_ascii_lowercase();
    if lower.contains("\\windows\\system32\\") {
        return "Windows System".to_string();
    }
    std::path::Path::new(&clean)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Startup App")
        .to_string()
}

pub fn list_startup_items() -> Vec<StartupItem> {
    let mut items = Vec::new();
    for scope in ["hkcu", "hklm", "hklm_wow64"] {
        let Some((hive, run_subkey, approved_subkey)) = scope_paths(scope) else {
            continue;
        };
        let root = RegKey::predef(hive);
        let Ok(run_key) = root.open_subkey(run_subkey) else {
            continue;
        };
        let approved_key = root.open_subkey(approved_subkey).ok();

        for (name, _) in run_key.enum_values().flatten() {
            let trimmed_name = name.trim();
            if trimmed_name.is_empty() {
                continue;
            }
            let command = run_key.get_value::<String, _>(&name).unwrap_or_default();
            let enabled = approved_key
                .as_ref()
                .and_then(|ak| ak.get_raw_value(&name).ok())
                .map(|rv| parse_startup_approved_enabled(&rv.bytes))
                .unwrap_or(true);
            let protected = is_protected_startup_name(&name, &command);
            items.push(StartupItem {
                id: format!("{}:{}", scope, name),
                publisher_hint: extract_publisher_hint(&command),
                name,
                command,
                scope: scope.to_string(),
                run_subkey: run_subkey.to_string(),
                approved_subkey: approved_subkey.to_string(),
                enabled,
                protected,
            });
        }
    }

    items.sort_by(|a, b| {
        b.enabled
            .cmp(&a.enabled)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    items
}

/// Enables or disables a Run startup entry safely via `StartupApproved` without deleting its command.
pub fn toggle_startup_item(
    scope: &str,
    name: &str,
    enable: bool,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    if name.trim().is_empty() {
        return Err("Startup entry name cannot be empty.".into());
    }
    let (hive, run_subkey, approved_subkey) =
        scope_paths(scope).ok_or_else(|| format!("Unsupported startup scope '{}'", scope))?;
    let root = RegKey::predef(hive);
    let run_key = root
        .open_subkey(run_subkey)
        .map_err(|e| format!("Cannot read startup registry key {}: {}", run_subkey, e))?;
    let command = run_key
        .get_value::<String, _>(name)
        .map_err(|_| format!("Startup entry '{}' was not found in {}", name, run_subkey))?;

    if !enable && is_protected_startup_name(name, &command) {
        return Err(format!(
            "Protected system startup entry '{}' cannot be disabled.",
            name
        ));
    }

    let state_word = if enable { "enabled" } else { "disabled" };
    if dry_run {
        return Ok(MaintenanceActionResult {
            action_id: format!("startup_{}", name),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Would mark startup '{}' as {}", name, state_word),
            logs: vec![format!(
                "[DRY-RUN] {}\\{} -> StartupApproved (12 bytes, first byte 0x{:02X})",
                approved_subkey,
                name,
                if enable { 0x02 } else { 0x03 }
            )],
        });
    }

    let approved_key = root
        .create_subkey(approved_subkey)
        .and_then(|_| root.open_subkey_with_flags(approved_subkey, KEY_WRITE))
        .map_err(|e| {
            format!(
                "Failed to open StartupApproved key '{}' (Administrator rights may be required for HKLM): {}",
                approved_subkey, e
            )
        })?;

    let rv = RegValue {
        bytes: build_startup_approved_bytes(enable).into(),
        vtype: REG_BINARY,
    };
    approved_key
        .set_raw_value(name, &rv)
        .map_err(|e| format!("Failed to update StartupApproved for '{}': {}", name, e))?;

    Ok(MaintenanceActionResult {
        action_id: format!("startup_{}", name),
        dry_run: false,
        success: true,
        summary: format!("Startup entry '{}' is now {}", name, state_word),
        logs: vec![format!(
            "Updated {}\\{} via REG_BINARY StartupApproved ({})",
            approved_subkey, name, state_word
        )],
    })
}
