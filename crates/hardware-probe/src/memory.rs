use serde::{Deserialize, Serialize};
use sysinfo::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryChannelMode {
    SingleChannel,
    DualChannel,
    MultiChannel,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub total_gb: f64,
    pub used_gb: f64,
    pub populated_dimms: usize,
    pub total_slots: usize,
    pub channel_mode: MemoryChannelMode,
}

/// Parses raw SMBIOS firmware table (RSMB) to count total Type 17 slots and populated DIMMs (size > 0).
pub fn parse_smbios_memory_dimms(raw_rsmb: &[u8]) -> (usize, usize) {
    // RawSMBIOSData header: Used20CallingMethod (1), Major (1), Minor (1), DmiRevision (1), Length (4)
    if raw_rsmb.len() < 8 {
        return (0, 0);
    }
    let table_len = u32::from_le_bytes([raw_rsmb[4], raw_rsmb[5], raw_rsmb[6], raw_rsmb[7]]) as usize;
    let table = &raw_rsmb[8..raw_rsmb.len().min(8 + table_len)];

    let mut total_slots = 0usize;
    let mut populated_dimms = 0usize;
    let mut idx = 0usize;

    while idx + 4 <= table.len() {
        let struct_type = table[idx];
        let struct_len = table[idx + 1] as usize;
        if struct_len < 4 || idx + struct_len > table.len() {
            break;
        }

        if struct_type == 127 {
            break;
        }

        if struct_type == 17 && struct_len >= 0x0E {
            total_slots += 1;
            let size_field = u16::from_le_bytes([table[idx + 0x0C], table[idx + 0x0D]]);
            if size_field == 0x7FFF {
                if struct_len >= 0x20 {
                    // Extended Size at offset 0x1C (4 bytes)
                    let ext = u32::from_le_bytes([
                        table[idx + 0x1C],
                        table[idx + 0x1D],
                        table[idx + 0x1E],
                        table[idx + 0x1F],
                    ]);
                    if ext > 0 {
                        populated_dimms += 1;
                    }
                }
            } else if size_field > 0 && size_field != 0xFFFF {
                populated_dimms += 1;
            }
        }

        // Advance past formatted area + double-null terminated string section
        let mut cursor = idx + struct_len;
        while cursor + 1 < table.len() {
            if table[cursor] == 0 && table[cursor + 1] == 0 {
                cursor += 2;
                break;
            }
            cursor += 1;
        }
        if cursor <= idx + struct_len {
            break;
        }
        idx = cursor;
    }

    (total_slots, populated_dimms)
}

pub fn read_raw_smbios_table() -> Option<Vec<u8>> {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, FIRMWARE_TABLE_PROVIDER};

    let sig = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
    let size = unsafe { GetSystemFirmwareTable(sig, 0, None) };
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let written = unsafe { GetSystemFirmwareTable(sig, 0, Some(&mut buf)) };
    if written == 0 {
        None
    } else {
        buf.truncate(written as usize);
        Some(buf)
    }
}

pub fn classify_channel_mode(populated_dimms: usize) -> MemoryChannelMode {
    match populated_dimms {
        0 => MemoryChannelMode::Unknown,
        1 => MemoryChannelMode::SingleChannel,
        2 => MemoryChannelMode::DualChannel,
        _ => MemoryChannelMode::MultiChannel,
    }
}

pub fn probe_memory() -> MemoryInfo {
    let (total_gb, used_gb) = match System::new() {
        Ok(mut sys) => {
            sys.refresh_memory();
            (
                (sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0),
                (sys.used_memory() as f64) / (1024.0 * 1024.0 * 1024.0),
            )
        }
        Err(_) => (0.0, 0.0),
    };

    let (total_slots, populated_dimms) = read_raw_smbios_table()
        .map(|raw| parse_smbios_memory_dimms(&raw))
        .unwrap_or((0, 0));

    let channel_mode = classify_channel_mode(populated_dimms);

    MemoryInfo {
        total_gb: (total_gb * 10.0).round() / 10.0,
        used_gb: (used_gb * 10.0).round() / 10.0,
        populated_dimms,
        total_slots,
        channel_mode,
    }
}
