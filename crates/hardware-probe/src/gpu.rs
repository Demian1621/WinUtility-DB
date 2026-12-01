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
            upper.contains("RADEON(TM) GRAPHICS")
                || upper.contains("VEGA")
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
            let matches_amd = provider.to_ascii_uppercase().contains("AMD")
                || provider.to_ascii_uppercase().contains("ATI")
                || desc.to_ascii_uppercase().contains("RADEON");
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

fn probe_rebar_status(_adapters: &[GpuInfo]) -> RebarStatus {
    // Check PCI display class registry hints; never claim Enabled unless explicitly verified.
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(class_key) = hklm.open_subkey(
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}",
    ) {
        for subkey_name in class_key.enum_keys().flatten() {
            if let Ok(sub) = class_key.open_subkey(&subkey_name) {
                if let Ok(v) = sub.get_value::<u32, _>("KMD_EnableResizableBar") {
                    return if v != 0 {
                        RebarStatus::Enabled
                    } else {
                        RebarStatus::Disabled
                    };
                }
            }
        }
    }

    RebarStatus::Unknown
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

    let rebar_status = probe_rebar_status(&adapters);

    GraphicsSubsystemInfo {
        adapters,
        hags_enabled: read_hags_enabled(),
        mpo_state: read_mpo_state(),
        rebar_status,
    }
}
