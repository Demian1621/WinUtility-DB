use raw_cpuid::CpuId;
use serde::{Deserialize, Serialize};
use sysinfo::System;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CpuVendor {
    Intel,
    Amd,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RyzenX3dTier {
    None,
    SingleCcdX3d,
    DualCcdX3d,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuInfo {
    pub brand: String,
    pub vendor: CpuVendor,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub is_hybrid: bool,
    pub p_cores: usize,
    pub e_cores: usize,
    pub x3d_tier: RyzenX3dTier,
    pub amd_3dvcache_service_present: bool,
    pub ryzen_x3d_protection_active: bool,
}

pub fn classify_ryzen_x3d(brand: &str, physical_cores: usize) -> RyzenX3dTier {
    let upper = brand.to_ascii_uppercase();
    if !upper.contains("X3D") {
        return RyzenX3dTier::None;
    }

    // Dual-CCD X3D models: 7900X3D (12c), 7950X3D (16c), 9900X3D (12c), 9950X3D (16c)
    if upper.contains("7900X3D")
        || upper.contains("7950X3D")
        || upper.contains("9900X3D")
        || upper.contains("9950X3D")
        || physical_cores >= 12
    {
        RyzenX3dTier::DualCcdX3d
    } else {
        RyzenX3dTier::SingleCcdX3d
    }
}

fn detect_intel_hybrid_topology() -> (bool, usize, usize) {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, LOGICAL_PROCESSOR_RELATIONSHIP,
        PROCESSOR_RELATIONSHIP, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };

    // CPUID leaf 0x07 subleaf 0x00 EDX bit 15 = Hybrid CPU indicator (only query if max leaf >= 0x07)
    let max_leaf = raw_cpuid::cpuid!(0x00, 0x00).eax;
    let cpuid_hybrid =
        max_leaf >= 0x07 && (raw_cpuid::cpuid!(0x07, 0x00).edx & (1 << 15)) != 0;

    let mut len: u32 = 0;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
    }
    if len == 0 {
        return (cpuid_hybrid, 0, 0);
    }

    let word_len = (len as usize).div_ceil(8);
    let mut aligned = vec![0u64; word_len];
    let raw_ptr = aligned.as_mut_ptr() as *mut u8;
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(raw_ptr as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX),
            &mut len,
        )
    };
    if ok.is_err() {
        return (cpuid_hybrid, 0, 0);
    }

    let mut p_cores = 0usize;
    let mut e_cores = 0usize;
    let mut offset = 0usize;
    let proc_rel_min = 8usize + std::mem::size_of::<PROCESSOR_RELATIONSHIP>();

    // Note: `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX` union is 80 bytes (due to GROUP_RELATIONSHIP),
    // while `RelationProcessorCore` records are 48 bytes (8-byte header + 40-byte PROCESSOR_RELATIONSHIP).
    while offset + 8 <= len as usize {
        let rel = unsafe {
            std::ptr::read_unaligned(raw_ptr.add(offset) as *const LOGICAL_PROCESSOR_RELATIONSHIP)
        };
        let entry_size =
            unsafe { std::ptr::read_unaligned(raw_ptr.add(offset + 4) as *const u32) } as usize;
        if entry_size < 8 || offset + entry_size > len as usize {
            break;
        }
        if rel == RelationProcessorCore && entry_size >= proc_rel_min {
            let proc_rel = unsafe {
                std::ptr::read_unaligned(raw_ptr.add(offset + 8) as *const PROCESSOR_RELATIONSHIP)
            };
            if proc_rel.EfficiencyClass > 0 {
                p_cores += 1;
            } else {
                e_cores += 1;
            }
        }
        offset += entry_size;
    }

    let is_hybrid = cpuid_hybrid || (p_cores > 0 && e_cores > 0);
    if !is_hybrid {
        // When not hybrid, all cores share efficiency class 0
        (false, p_cores + e_cores, 0)
    } else {
        (true, p_cores, e_cores)
    }
}

fn service_exists_in_registry(service_name: &str) -> bool {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(format!(
        "SYSTEM\\CurrentControlSet\\Services\\{}",
        service_name
    ))
    .is_ok()
}

pub fn probe_cpu() -> CpuInfo {
    let cpuid = CpuId::new();
    let vendor_str = cpuid
        .get_vendor_info()
        .map(|v| v.as_str().to_string())
        .unwrap_or_default();

    let vendor = match vendor_str.as_str() {
        "GenuineIntel" => CpuVendor::Intel,
        "AuthenticAMD" => CpuVendor::Amd,
        _ => CpuVendor::Unknown,
    };

    let brand = cpuid
        .get_processor_brand_string()
        .map(|b| b.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if let Ok(mut sys) = System::new() {
                sys.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());
                sys.cpus()
                    .first()
                    .map(|c| c.brand().trim().to_string())
                    .unwrap_or_else(|| "Unknown CPU".to_string())
            } else {
                "Unknown CPU".to_string()
            }
        });

    let logical_cores = System::new()
        .map(|mut sys| {
            sys.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());
            sys.cpus().len().max(1)
        })
        .unwrap_or(1);
    let physical_cores = System::physical_core_count().unwrap_or(logical_cores);

    let (is_hybrid, p_cores, e_cores) = if vendor == CpuVendor::Intel {
        detect_intel_hybrid_topology()
    } else {
        (false, physical_cores, 0)
    };

    let x3d_tier = if vendor == CpuVendor::Amd {
        classify_ryzen_x3d(&brand, physical_cores)
    } else {
        RyzenX3dTier::None
    };

    let amd_3dvcache_service_present = vendor == CpuVendor::Amd
        && (service_exists_in_registry("amd3dvcacheSvc") || service_exists_in_registry("amd3dvcache"));
    // Guard applies strictly to Dual-CCD X3D CPUs (standard Ryzen CPUs often have the chipset driver key installed)
    let ryzen_x3d_protection_active = x3d_tier == RyzenX3dTier::DualCcdX3d;

    CpuInfo {
        brand,
        vendor,
        physical_cores,
        logical_cores,
        is_hybrid,
        p_cores,
        e_cores,
        x3d_tier,
        amd_3dvcache_service_present,
        ryzen_x3d_protection_active,
    }
}
