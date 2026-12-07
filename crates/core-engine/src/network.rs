use crate::maintenance::MaintenanceActionResult;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, UdpSocket};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_WRITE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsPresetInfo {
    pub id: String,
    pub name: String,
    pub ipv4_primary: String,
    pub ipv4_secondary: String,
    pub doh_template: Option<String>,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkAdapterDnsInfo {
    pub interface_index: u32,
    pub interface_alias: String,
    pub interface_description: String,
    pub interface_guid: String,
    pub status: String,
    pub current_dns_ipv4: Vec<String>,
    pub is_dhcp_dns: bool,
    pub active_preset_id: String,
    pub nagle_disabled: bool,
    pub has_backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsBackupRecord {
    pub interface_guid: String,
    pub interface_alias: String,
    pub previous_is_dhcp: bool,
    pub previous_dns_ipv4: Vec<String>,
    pub saved_at: String,
}

#[derive(Debug, Deserialize)]
struct PsNetAdapterRow {
    interface_index: u32,
    interface_alias: String,
    interface_description: String,
    interface_guid: String,
    status: String,
    #[serde(default)]
    current_dns_ipv4: Vec<String>,
}

pub fn dns_presets() -> Vec<DnsPresetInfo> {
    vec![
        DnsPresetInfo {
            id: "dhcp".into(),
            name: "DHCP (Router / ISP)".into(),
            ipv4_primary: String::new(),
            ipv4_secondary: String::new(),
            doh_template: None,
            category: "automatic".into(),
        },
        DnsPresetInfo {
            id: "cloudflare".into(),
            name: "Cloudflare".into(),
            ipv4_primary: "1.1.1.1".into(),
            ipv4_secondary: "1.0.0.1".into(),
            doh_template: Some("https://cloudflare-dns.com/dns-query".into()),
            category: "speed".into(),
        },
        DnsPresetInfo {
            id: "cloudflare_security".into(),
            name: "Cloudflare Malware Block".into(),
            ipv4_primary: "1.1.1.2".into(),
            ipv4_secondary: "1.0.0.2".into(),
            doh_template: Some("https://security.cloudflare-dns.com/dns-query".into()),
            category: "security".into(),
        },
        DnsPresetInfo {
            id: "google".into(),
            name: "Google Public DNS".into(),
            ipv4_primary: "8.8.8.8".into(),
            ipv4_secondary: "8.8.4.4".into(),
            doh_template: Some("https://dns.google/dns-query".into()),
            category: "speed".into(),
        },
        DnsPresetInfo {
            id: "quad9".into(),
            name: "Quad9 Security & Privacy".into(),
            ipv4_primary: "9.9.9.9".into(),
            ipv4_secondary: "149.112.112.112".into(),
            doh_template: Some("https://dns.quad9.net/dns-query".into()),
            category: "privacy".into(),
        },
        DnsPresetInfo {
            id: "adguard".into(),
            name: "AdGuard DNS (Ad & Tracker Block)".into(),
            ipv4_primary: "94.140.14.14".into(),
            ipv4_secondary: "94.140.15.15".into(),
            doh_template: Some("https://dns.adguard-dns.com/dns-query".into()),
            category: "adblock".into(),
        },
    ]
}

/// Strictly validates Windows adapter GUID syntax `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn is_valid_interface_guid(guid: &str) -> bool {
    let bytes = guid.as_bytes();
    if bytes.len() != 38 || bytes[0] != b'{' || bytes[37] != b'}' {
        return false;
    }
    for (idx, &b) in bytes.iter().enumerate().take(37).skip(1) {
        if matches!(idx, 9 | 14 | 19 | 24) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Identifies the matching known DNS preset from live IPv4 DNS servers + DHCP state.
pub fn detect_dns_preset(servers: &[String], is_dhcp: bool) -> String {
    if is_dhcp {
        return "dhcp".into();
    }
    let Some(first) = servers.first().map(|s| s.trim()) else {
        return "custom".into();
    };
    for preset in dns_presets() {
        if preset.id != "dhcp" && preset.ipv4_primary == first {
            return preset.id;
        }
    }
    "custom".into()
}

fn tcpip_interface_subkey(guid: &str) -> String {
    format!(
        r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{}",
        guid
    )
}

fn dns_backup_path(backup_dir: &Path, guid: &str) -> PathBuf {
    let clean: String = guid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    backup_dir
        .join("dns_backups")
        .join(format!("{}.json", clean.to_ascii_lowercase()))
}

fn read_adapter_reg_state(guid: &str) -> (bool, Vec<String>, bool) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(key) = hklm.open_subkey(tcpip_interface_subkey(guid)) else {
        return (true, Vec::new(), false);
    };
    let nameserver = key.get_value::<String, _>("NameServer").unwrap_or_default();
    let static_ips: Vec<String> = nameserver
        .split([',', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    let is_dhcp = static_ips.is_empty();
    let ack = key.get_value::<u32, _>("TcpAckFrequency").unwrap_or(0);
    let nodelay = key.get_value::<u32, _>("TCPNoDelay").unwrap_or(0);
    (is_dhcp, static_ips, ack == 1 && nodelay == 1)
}

pub fn list_network_adapters(backup_dir: &Path) -> Vec<NetworkAdapterDnsInfo> {
    let ps = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $adapters = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { $dns = (Get-DnsClientServerAddress -InterfaceIndex $_.InterfaceIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -First 1).ServerAddresses; [pscustomobject]@{ interface_index = [uint32]$_.InterfaceIndex; interface_alias = [string]$_.Name; interface_description = [string]$_.InterfaceDescription; interface_guid = [string]$_.InterfaceGuid; status = [string]$_.Status; current_dns_ipv4 = @($dns | Where-Object { $_ }) } }); ConvertTo-Json -InputObject $adapters -Depth 4 -Compress";
    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let rows: Vec<PsNetAdapterRow> = serde_json::from_str(trimmed).unwrap_or_default();

    let mut result = Vec::new();
    for r in rows {
        if r.interface_index == 0 || !is_valid_interface_guid(&r.interface_guid) {
            continue;
        }
        let (is_dhcp, static_reg_ips, nagle_disabled) = read_adapter_reg_state(&r.interface_guid);
        let effective_dns = if !r.current_dns_ipv4.is_empty() {
            r.current_dns_ipv4
        } else {
            static_reg_ips
        };
        let active_preset_id = detect_dns_preset(&effective_dns, is_dhcp);
        let has_backup = dns_backup_path(backup_dir, &r.interface_guid).exists();
        result.push(NetworkAdapterDnsInfo {
            interface_index: r.interface_index,
            interface_alias: r.interface_alias,
            interface_description: r.interface_description,
            interface_guid: r.interface_guid,
            status: r.status,
            current_dns_ipv4: effective_dns,
            is_dhcp_dns: is_dhcp,
            active_preset_id,
            nagle_disabled,
            has_backup,
        });
    }
    result
}

fn save_dns_backup_if_missing(
    backup_dir: &Path,
    interface_guid: &str,
    interface_alias: &str,
) -> Result<(), String> {
    let path = dns_backup_path(backup_dir, interface_guid);
    if path.exists() {
        return Ok(());
    }
    let (prev_is_dhcp, prev_ips, _) = read_adapter_reg_state(interface_guid);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create dns_backups directory: {}", e))?;
    }
    let rec = DnsBackupRecord {
        interface_guid: interface_guid.to_string(),
        interface_alias: interface_alias.to_string(),
        previous_is_dhcp: prev_is_dhcp,
        previous_dns_ipv4: prev_ips,
        saved_at: Utc::now().to_rfc3339(),
    };
    let json = serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| format!("Failed to write DNS backup: {}", e))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Failed to finalize DNS backup: {}", e))
}

fn run_ps_network(cmd: &str) -> Result<String, String> {
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("PowerShell execution error: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if !err.is_empty() {
            err
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("Network command exited with {:?}", out.status.code())
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn flush_dns_cache() -> String {
    match Command::new("ipconfig.exe")
        .arg("/flushdns")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => "Flushed Windows DNS resolver cache.".into(),
        Ok(o) => format!("ipconfig /flushdns returned {:?}", o.status.code()),
        Err(e) => format!("ipconfig /flushdns failed: {}", e),
    }
}

pub fn apply_dns_preset(
    interface_index: u32,
    interface_guid: &str,
    preset_id: &str,
    enable_doh: bool,
    dry_run: bool,
    backup_dir: &Path,
) -> Result<MaintenanceActionResult, String> {
    if interface_index == 0 || !is_valid_interface_guid(interface_guid) {
        return Err("Invalid network adapter index or GUID.".into());
    }
    let preset = dns_presets()
        .into_iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| format!("Unsupported DNS preset '{}'", preset_id))?;

    if dry_run {
        let cmd_desc = if preset.id == "dhcp" {
            format!("Set-DnsClientServerAddress -InterfaceIndex {} -ResetServerAddresses", interface_index)
        } else {
            let doh_note = if enable_doh && preset.doh_template.is_some() {
                " + Add-DnsClientDohServerAddress"
            } else {
                ""
            };
            format!(
                "Set-DnsClientServerAddress -InterfaceIndex {} -ServerAddresses ('{}','{}'){}",
                interface_index, preset.ipv4_primary, preset.ipv4_secondary, doh_note
            )
        };
        return Ok(MaintenanceActionResult {
            action_id: format!("dns_{}", preset.id),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Would apply {} to interface #{}", preset.name, interface_index),
            logs: vec![format!("[DRY-RUN] {}", cmd_desc)],
        });
    }

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if hklm.open_subkey(tcpip_interface_subkey(interface_guid)).is_err() {
        return Err("Network adapter GUID not found in Tcpip registry interfaces.".into());
    }

    let alias_hint = format!("Interface #{}", interface_index);
    save_dns_backup_if_missing(backup_dir, interface_guid, &alias_hint)?;

    let mut notes = Vec::new();
    if preset.id == "dhcp" {
        let cmd = format!(
            "Set-DnsClientServerAddress -InterfaceIndex {} -ResetServerAddresses -ErrorAction Stop",
            interface_index
        );
        run_ps_network(&cmd)?;
        notes.push("Restored IPv4 DNS to automatic DHCP.".to_string());
    } else {
        let cmd = format!(
            "Set-DnsClientServerAddress -InterfaceIndex {} -ServerAddresses ('{}','{}') -ErrorAction Stop",
            interface_index, preset.ipv4_primary, preset.ipv4_secondary
        );
        run_ps_network(&cmd)?;
        notes.push(format!(
            "Set IPv4 DNS on #{} to {} / {}.",
            interface_index, preset.ipv4_primary, preset.ipv4_secondary
        ));

        if enable_doh {
            if let Some(tpl) = preset.doh_template {
                let doh_ps = format!(
                    "if (Get-Command Add-DnsClientDohServerAddress -ErrorAction SilentlyContinue) {{ foreach ($ip in @('{}','{}')) {{ if (Get-DnsClientDohServerAddress -ServerAddress $ip -ErrorAction SilentlyContinue) {{ Set-DnsClientDohServerAddress -ServerAddress $ip -DohTemplate '{}' -AllowFallbackToUdp $true -AutoUpgrade $true -ErrorAction SilentlyContinue }} else {{ Add-DnsClientDohServerAddress -ServerAddress $ip -DohTemplate '{}' -AllowFallbackToUdp $true -AutoUpgrade $true -ErrorAction SilentlyContinue }} }} }} else {{ Write-Output 'DOH_UNSUPPORTED' }}",
                    preset.ipv4_primary, preset.ipv4_secondary, tpl, tpl
                );
                match run_ps_network(&doh_ps) {
                    Ok(out) if out.contains("DOH_UNSUPPORTED") => {
                        notes.push("Native Windows DoH cmdlets require Windows 11 / Server 2022; standard DNSv4 applied.".into());
                    }
                    Ok(_) => notes.push(format!("Configured Windows DoH template ({}).", tpl)),
                    Err(e) => notes.push(format!("DoH configuration skipped: {}", e)),
                }
            }
        }
    }

    notes.push(flush_dns_cache());

    Ok(MaintenanceActionResult {
        action_id: format!("dns_{}", preset.id),
        dry_run: false,
        success: true,
        summary: format!("Applied DNS preset '{}' on interface #{}", preset.name, interface_index),
        logs: notes,
    })
}

pub fn restore_dns_backup(
    interface_index: u32,
    interface_guid: &str,
    dry_run: bool,
    backup_dir: &Path,
) -> Result<MaintenanceActionResult, String> {
    if interface_index == 0 || !is_valid_interface_guid(interface_guid) {
        return Err("Invalid network adapter index or GUID.".into());
    }
    let path = dns_backup_path(backup_dir, interface_guid);
    if !path.exists() {
        return Err("No saved DNS backup found for this network adapter.".into());
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read DNS backup: {}", e))?;
    let rec: DnsBackupRecord = serde_json::from_str(&raw)
        .map_err(|e| format!("Corrupted DNS backup file: {}", e))?;

    for ip in &rec.previous_dns_ipv4 {
        ip.parse::<Ipv4Addr>()
            .map_err(|_| format!("Invalid saved IPv4 address in DNS backup: '{}'", ip))?;
    }

    if dry_run {
        let mode = if rec.previous_is_dhcp || rec.previous_dns_ipv4.is_empty() {
            "DHCP".to_string()
        } else {
            rec.previous_dns_ipv4.join(", ")
        };
        return Ok(MaintenanceActionResult {
            action_id: "dns_restore".into(),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Would restore previous DNS ({}) on interface #{}", mode, interface_index),
            logs: vec![format!("[DRY-RUN] Restore from backup {}", path.display())],
        });
    }

    if rec.previous_is_dhcp || rec.previous_dns_ipv4.is_empty() {
        let cmd = format!(
            "Set-DnsClientServerAddress -InterfaceIndex {} -ResetServerAddresses -ErrorAction Stop",
            interface_index
        );
        run_ps_network(&cmd)?;
    } else {
        let quoted: Vec<String> = rec
            .previous_dns_ipv4
            .iter()
            .map(|ip| format!("'{}'", ip))
            .collect();
        let cmd = format!(
            "Set-DnsClientServerAddress -InterfaceIndex {} -ServerAddresses @({}) -ErrorAction Stop",
            interface_index,
            quoted.join(",")
        );
        run_ps_network(&cmd)?;
    }

    let _ = std::fs::remove_file(&path);
    let flush_note = flush_dns_cache();

    Ok(MaintenanceActionResult {
        action_id: "dns_restore".into(),
        dry_run: false,
        success: true,
        summary: format!("Restored original DNS configuration on interface #{}", interface_index),
        logs: vec![flush_note],
    })
}

pub fn set_adapter_nagle(
    interface_guid: &str,
    disable_nagle: bool,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    if !is_valid_interface_guid(interface_guid) {
        return Err("Invalid network adapter GUID.".into());
    }
    let subkey = tcpip_interface_subkey(interface_guid);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if hklm.open_subkey(&subkey).is_err() {
        return Err(format!("Network interface registry key '{}' not found.", interface_guid));
    }

    if dry_run {
        return Ok(MaintenanceActionResult {
            action_id: "nagle_toggle".into(),
            dry_run: true,
            success: true,
            summary: format!(
                "[DRY-RUN] Would {} Nagle's algorithm (TcpAckFrequency / TCPNoDelay) on {}",
                if disable_nagle { "disable" } else { "restore Windows default for" },
                interface_guid
            ),
            logs: vec![format!("[DRY-RUN] Target interface key: {}", subkey)],
        });
    }

    let writable = hklm.open_subkey_with_flags(&subkey, KEY_WRITE).map_err(|e| {
        format!(
            "Administrator privileges required to modify Tcpip interface {}: {}",
            interface_guid, e
        )
    })?;

    if disable_nagle {
        writable
            .set_value("TcpAckFrequency", &1u32)
            .map_err(|e| e.to_string())?;
        writable
            .set_value("TCPNoDelay", &1u32)
            .map_err(|e| e.to_string())?;
    } else {
        for name in ["TcpAckFrequency", "TCPNoDelay"] {
            match writable.delete_value(name) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    Ok(MaintenanceActionResult {
        action_id: "nagle_toggle".into(),
        dry_run: false,
        success: true,
        summary: format!(
            "{} Nagle's algorithm on interface {}",
            if disable_nagle { "Disabled" } else { "Restored Windows default for" },
            interface_guid
        ),
        logs: vec![format!("Updated {}", subkey)],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsBenchmarkEntry {
    pub preset_id: String,
    pub name: String,
    pub server_ip: String,
    pub latency_ms: Option<u32>,
    pub reachable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TcpStackStatus {
    pub rss_enabled: Option<bool>,
    pub rsc_enabled: Option<bool>,
    pub autotuning_level: String,
    pub ecn_capability: String,
    pub timestamps: String,
}

/// Builds a 33-byte DNS standard query packet (ID + flags + QDCOUNT=1 + `one.one.one.one` + A/IN).
pub fn build_dns_query_packet(tx_id: u16) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(33);
    pkt.extend_from_slice(&tx_id.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // RD=1
    pkt.extend_from_slice(&[0x00, 0x01]); // QDCOUNT=1
    pkt.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    pkt.extend_from_slice(&[
        3, b'o', b'n', b'e', 3, b'o', b'n', b'e', 3, b'o', b'n', b'e', 3, b'o', b'n', b'e', 0,
    ]);
    pkt.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]); // QTYPE=A, QCLASS=IN
    pkt
}

pub fn measure_single_dns_udp(ip: &str) -> Option<u32> {
    let addr = format!("{}:53", ip);
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    let timeout = Duration::from_millis(1200);
    let _ = sock.set_read_timeout(Some(timeout));
    let _ = sock.set_write_timeout(Some(timeout));

    let mut best_ms: Option<u32> = None;
    let mut recv_buf = [0u8; 512];
    for attempt in 0u16..2 {
        let tx_id = 0x51A0u16.wrapping_add(attempt);
        let query = build_dns_query_packet(tx_id);
        let started = Instant::now();
        if sock.send_to(&query, &addr).is_err() {
            continue;
        }
        if let Ok((len, _)) = sock.recv_from(&mut recv_buf) {
            if len >= 12 && recv_buf[0..2] == tx_id.to_be_bytes() {
                let elapsed_ms = started.elapsed().as_millis().max(1) as u32;
                best_ms = Some(best_ms.map_or(elapsed_ms, |b| b.min(elapsed_ms)));
            }
        }
    }
    best_ms
}

pub fn benchmark_dns_presets() -> Vec<DnsBenchmarkEntry> {
    let targets: Vec<DnsPresetInfo> = dns_presets()
        .into_iter()
        .filter(|p| !p.ipv4_primary.is_empty())
        .collect();

    let mut results = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|p| {
                s.spawn(move || {
                    let latency = measure_single_dns_udp(&p.ipv4_primary);
                    DnsBenchmarkEntry {
                        preset_id: p.id.clone(),
                        name: p.name.clone(),
                        server_ip: p.ipv4_primary.clone(),
                        latency_ms: latency,
                        reachable: latency.is_some(),
                    }
                })
            })
            .collect();

        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect::<Vec<_>>()
    });

    results.sort_by_key(|e| e.latency_ms.unwrap_or(u32::MAX));
    results
}

#[derive(Debug, Deserialize)]
struct PsTcpStatus {
    rss: Option<String>,
    rsc: Option<String>,
    autotuning: Option<String>,
    ecn: Option<String>,
    timestamps: Option<String>,
}

fn parse_enabled_flag(raw: Option<String>) -> Option<bool> {
    let val = raw?.trim().to_ascii_lowercase();
    if val.contains("enabled") {
        Some(true)
    } else if val.contains("disabled") {
        Some(false)
    } else {
        None
    }
}

pub fn probe_tcp_stack_status() -> TcpStackStatus {
    let ps = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $off = Get-NetOffloadGlobalSetting -ErrorAction SilentlyContinue; $tcp = Get-NetTCPSetting -SettingName Internet -ErrorAction SilentlyContinue; [pscustomobject]@{ rss=[string]$off.ReceiveSideScaling; rsc=[string]$off.ReceiveSegmentCoalescing; autotuning=[string]$tcp.AutoTuningLevelLocal; ecn=[string]$tcp.EcnCapability; timestamps=[string]$tcp.Timestamps } | ConvertTo-Json -Compress";
    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return TcpStackStatus {
            rss_enabled: None,
            rsc_enabled: None,
            autotuning_level: "Unknown".into(),
            ecn_capability: "Unknown".into(),
            timestamps: "Unknown".into(),
        };
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let parsed: PsTcpStatus = serde_json::from_str(text.trim()).unwrap_or(PsTcpStatus {
        rss: None,
        rsc: None,
        autotuning: None,
        ecn: None,
        timestamps: None,
    });
    TcpStackStatus {
        rss_enabled: parse_enabled_flag(parsed.rss),
        rsc_enabled: parse_enabled_flag(parsed.rsc),
        autotuning_level: parsed
            .autotuning
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unknown".into()),
        ecn_capability: parsed
            .ecn
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unknown".into()),
        timestamps: parsed
            .timestamps
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unknown".into()),
    }
}

pub fn apply_tcp_stack_profile(profile: &str, dry_run: bool) -> Result<MaintenanceActionResult, String> {
    let cmds: Vec<&[&str]> = match profile {
        "low_latency" => vec![
            &["int", "tcp", "set", "global", "rss=enabled"],
            &["int", "tcp", "set", "global", "autotuninglevel=normal"],
            &["int", "tcp", "set", "global", "rsc=disabled"],
            &["int", "tcp", "set", "global", "timestamps=disabled"],
        ],
        "ecn_enable" => vec![&["int", "tcp", "set", "global", "ecncapability=enabled"]],
        "ecn_disable" => vec![&["int", "tcp", "set", "global", "ecncapability=disabled"]],
        "windows_default" => vec![
            &["int", "tcp", "set", "global", "rss=enabled"],
            &["int", "tcp", "set", "global", "autotuninglevel=normal"],
            &["int", "tcp", "set", "global", "rsc=enabled"],
            &["int", "tcp", "set", "global", "ecncapability=default"],
            &["int", "tcp", "set", "global", "timestamps=default"],
        ],
        _ => return Err(format!("Unsupported TCP stack profile '{}'", profile)),
    };

    if dry_run {
        let logs = cmds
            .into_iter()
            .map(|args| format!("[DRY-RUN] netsh {}", args.join(" ")))
            .collect();
        return Ok(MaintenanceActionResult {
            action_id: format!("tcp_{}", profile),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Would apply TCP stack profile '{}'", profile),
            logs,
        });
    }

    let mut logs = Vec::new();
    for args in cmds {
        let out = Command::new("netsh.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to run netsh {}: {}", args.join(" "), e))?;
        let line = format!("netsh {} -> exit {:?}", args.join(" "), out.status.code());
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(format!("{} ({} {})", line, stdout, err));
        }
        logs.push(line);
    }

    Ok(MaintenanceActionResult {
        action_id: format!("tcp_{}", profile),
        dry_run: false,
        success: true,
        summary: format!("Applied TCP stack profile '{}'", profile),
        logs,
    })
}
