use serde::{Deserialize, Serialize};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebarStatus {
    Enabled,
    Disabled,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MpoState {
    Default,
    SmartFix,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_mb: u64,
    pub is_integrated: bool,
    pub ulps_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsSubsystemInfo {
    pub adapters: Vec<GpuInfo>,
    pub hags_enabled: Option<bool>,
    pub mpo_state: MpoState,
    pub rebar_status: RebarStatus,
    #[serde(default)]
    pub rebar_bar_mb: Option<u64>,
}

pub fn vendor_from_pci_id(vendor_id: u32, name: &str) -> GpuVendor {
    match vendor_id {
        0x10DE => GpuVendor::Nvidia,
        0x1002 => GpuVendor::Amd,
        0x8086 => GpuVendor::Intel,
        _ => {
            let upper = name.to_ascii_uppercase();
            if upper.contains("NVIDIA") {
                GpuVendor::Nvidia
            } else if upper.contains("AMD") || upper.contains("RADEON") {
                GpuVendor::Amd
            } else if upper.contains("INTEL") {
                GpuVendor::Intel
            } else {
                GpuVendor::Unknown
            }
        }
    }
}

pub fn classify_is_integrated(vendor: GpuVendor, name: &str, dedicated_vram_mb: u64) -> bool {
    let upper = name.to_ascii_uppercase();
    match vendor {
        GpuVendor::Intel => !upper.contains("ARC A") && !upper.contains("ARC B") && dedicated_vram_mb <= 1024,
        GpuVendor::Amd => {
            let is_discrete_vega = upper.contains("RX VEGA")
                || upper.contains("VEGA 56")
                || upper.contains("VEGA 64")
                || upper.contains("VEGA FRONTIER");
            upper.contains("RADEON(TM) GRAPHICS")
                || (upper.contains("VEGA") && !is_discrete_vega && dedicated_vram_mb <= 2048)
                || upper.contains("780M")
                || upper.contains("680M")
                || upper.contains("890M")
                || dedicated_vram_mb <= 1024
        }
        GpuVendor::Nvidia => false,
        GpuVendor::Unknown => dedicated_vram_mb <= 512,
    }
}

fn read_amd_ulps_state() -> Option<bool> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let class_key = hklm
        .open_subkey("SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}")
        .ok()?;

    for subkey_name in class_key.enum_keys().flatten() {
        if let Ok(sub) = class_key.open_subkey(&subkey_name) {
            let provider: String = sub.get_value("ProviderName").unwrap_or_default();
            let desc: String = sub.get_value("DriverDesc").unwrap_or_default();
            let p_up = provider.to_ascii_uppercase();
            let d_up = desc.to_ascii_uppercase();
            let matches_amd = p_up.contains("AMD")
                || p_up.contains("ATI")
                || p_up.contains("ADVANCED MICRO DEVICES")
                || d_up.contains("RADEON")
                || d_up.contains("AMD");
            if matches_amd {
                if let Ok(val) = sub.get_value::<u32, _>("EnableUlps") {
                    return Some(val != 0);
                }
            }
        }
    }
    None
}

fn read_hags_enabled() -> Option<bool> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey("SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers")
        .ok()?;
    let val: u32 = key.get_value("HwSchMode").ok()?;
    Some(val == 2)
}

fn read_mpo_state() -> MpoState {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(dwm) = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows\\Dwm") {
        if let Ok(test_mode) = dwm.get_value::<u32, _>("OverlayTestMode") {
            if test_mode == 5 {
                return MpoState::Disabled;
            }
        }
        if let Ok(min_fps) = dwm.get_value::<u32, _>("OverlayMinFPS") {
            if min_fps == 0 {
                return MpoState::SmartFix;
            }
        }
    }
    MpoState::Default
}

/// Parses a Windows `CM_RESOURCE_LIST` (`AllocConfig` / `BootConfig`) raw byte blob (x64 20-byte
/// `CM_PARTIAL_RESOURCE_DESCRIPTOR` layout) and returns the largest PCIe Memory/LargeMemory BAR in MiB.
pub fn parse_cm_resource_list_max_bar_mb(raw: &[u8]) -> Option<u64> {
    if raw.len() < 20 {
        return None;
    }
    let full_count = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    if full_count == 0 {
        return None;
    }
    let partial_count = u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]) as usize;
    let mut max_bytes: u64 = 0;
    let mut found_mem = false;
    let mut off = 20usize;
    let desc_stride = 20usize;

    for _ in 0..partial_count {
        if off + desc_stride > raw.len() {
            break;
        }
        let res_type = raw[off];
        let flags = u16::from_le_bytes([raw[off + 2], raw[off + 3]]);
        let raw_len = u32::from_le_bytes([raw[off + 12], raw[off + 13], raw[off + 14], raw[off + 15]]) as u64;

        let size_bytes = match res_type {
            0x03 => Some(raw_len), // CmResourceTypeMemory
            0x07 => {
                // CmResourceTypeMemoryLarge
                if (flags & 0x0200) != 0 {
                    Some(raw_len << 8)
                } else if (flags & 0x0400) != 0 {
                    Some(raw_len << 16)
                } else if (flags & 0x0800) != 0 {
                    Some(raw_len << 32)
                } else {
                    Some(raw_len)
                }
            }
            _ => None,
        };

        if let Some(sz) = size_bytes {
            found_mem = true;
            if sz > max_bytes {
                max_bytes = sz;
            }
        }
        off += desc_stride;
    }

    if found_mem {
        Some(max_bytes / (1024 * 1024))
    } else {
        None
    }
}

fn probe_rebar_status(adapters: &[GpuInfo]) -> (RebarStatus, Option<u64>) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let discrete_gpus: Vec<&GpuInfo> = adapters.iter().filter(|a| !a.is_integrated).collect();
    let has_discrete_gpu = !discrete_gpus.is_empty();
    let discrete_pci_prefixes: Vec<String> = discrete_gpus
        .iter()
        .filter(|g| g.vendor_id != 0 && g.device_id != 0)
        .map(|g| format!("VEN_{:04X}&DEV_{:04X}", g.vendor_id, g.device_id))
        .collect();

    // 1. Inspect actual PCI device Control\AllocConfig memory BAR ranges under Enum\PCI.
    // Prefer matching discrete GPU VEN/DEV IDs so an iGPU aperture BAR does not mask a discrete GPU.
    let mut discrete_bar_mb: Option<u64> = None;
    let mut any_bar_mb: Option<u64> = None;
    if let Ok(pci_root) = hklm.open_subkey("SYSTEM\\CurrentControlSet\\Enum\\PCI") {
        for dev_id in pci_root.enum_keys().flatten() {
            let dev_up = dev_id.to_ascii_uppercase();
            let matches_discrete = discrete_pci_prefixes
                .iter()
                .any(|pref| dev_up.contains(pref));
            if let Ok(dev_key) = pci_root.open_subkey(&dev_id) {
                for inst in dev_key.enum_keys().flatten() {
                    if let Ok(inst_key) = dev_key.open_subkey(&inst) {
                        let class_guid: String = inst_key.get_value("ClassGUID").unwrap_or_default();
                        if !class_guid.eq_ignore_ascii_case("{4d36e968-e325-11ce-bfc1-08002be10318}") {
                            continue;
                        }
                        if let Ok(ctrl) = inst_key.open_subkey("Control") {
                            if let Ok(raw_val) = ctrl.get_raw_value("AllocConfig") {
                                if let Some(mb) = parse_cm_resource_list_max_bar_mb(&raw_val.bytes) {
                                    any_bar_mb = Some(any_bar_mb.map_or(mb, |prev| prev.max(mb)));
                                    if matches_discrete {
                                        discrete_bar_mb =
                                            Some(discrete_bar_mb.map_or(mb, |prev| prev.max(mb)));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let best_bar_mb = if !discrete_pci_prefixes.is_empty() {
        discrete_bar_mb.or(any_bar_mb)
    } else {
        any_bar_mb
    };

    if let Some(bar_mb) = best_bar_mb {
        if bar_mb > 256 {
            return (RebarStatus::Enabled, Some(bar_mb));
        }
        if has_discrete_gpu {
            return (RebarStatus::Disabled, Some(bar_mb));
        }
    }

    // 2. Fallback hint from display class key if available
    if let Ok(class_key) = hklm.open_subkey(
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}",
    ) {
        for subkey_name in class_key.enum_keys().flatten() {
            if let Ok(sub) = class_key.open_subkey(&subkey_name) {
                if let Ok(v) = sub.get_value::<u32, _>("KMD_EnableResizableBar") {
                    let st = if v != 0 {
                        RebarStatus::Enabled
                    } else {
                        RebarStatus::Disabled
                    };
                    return (st, best_bar_mb);
                }
            }
        }
    }

    (RebarStatus::Unknown, best_bar_mb)
}

pub fn probe_gpus() -> GraphicsSubsystemInfo {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    };

    let mut adapters = Vec::new();
    let amd_ulps = read_amd_ulps_state();

    if let Ok(factory) = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
        let mut index = 0u32;
        while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
            index += 1;
            if let Ok(desc) = unsafe { adapter.GetDesc1() } {
                if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                    continue;
                }
                let len = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..len])
                    .trim()
                    .to_string();
                let vendor = vendor_from_pci_id(desc.VendorId, &name);
                let vram_mb = (desc.DedicatedVideoMemory as u64) / (1024 * 1024);
                let is_integrated = classify_is_integrated(vendor, &name, vram_mb);

                adapters.push(GpuInfo {
                    name,
                    vendor,
                    vendor_id: desc.VendorId,
                    device_id: desc.DeviceId,
                    vram_mb,
                    is_integrated,
                    ulps_enabled: if vendor == GpuVendor::Amd {
                        amd_ulps
                    } else {
                        None
                    },
                });
            }
        }
    }

    let (rebar_status, rebar_bar_mb) = probe_rebar_status(&adapters);

    GraphicsSubsystemInfo {
        adapters,
        hags_enabled: read_hags_enabled(),
        mpo_state: read_mpo_state(),
        rebar_status,
        rebar_bar_mb,
    }
}
