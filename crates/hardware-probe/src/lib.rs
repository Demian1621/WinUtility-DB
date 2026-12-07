#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod battery;
pub mod cpu;
pub mod display_audio;
pub mod gpu;
pub mod memory;
pub mod os;
pub mod pci_msi;
pub mod power_chassis;
pub mod security;
pub mod storage;
pub mod telemetry;

use battery::{probe_battery_health, BatteryHealthInfo};
use cpu::{probe_cpu, CpuInfo, CpuVendor};
use display_audio::{probe_displays, DisplayMonitorInfo};
use gpu::{probe_gpus, GpuVendor, GraphicsSubsystemInfo};
use memory::{probe_memory, MemoryInfo};
use os::{probe_os, OsInfo};
use pci_msi::PciMsiDevice;
use power_chassis::{probe_power_chassis, FormFactor, PowerChassisInfo};
use security::{probe_security, SecurityInfo};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareCombo {
    pub combo_key: String,
    pub title_es: String,
    pub title_en: String,
    pub recommendations_es: Vec<String>,
    pub recommendations_en: Vec<String>,
    pub active_guards: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemProfile {
    pub os: OsInfo,
    pub cpu: CpuInfo,
    pub graphics: GraphicsSubsystemInfo,
    pub memory: MemoryInfo,
    pub power: PowerChassisInfo,
    pub battery_health: BatteryHealthInfo,
    pub msi_devices: Vec<PciMsiDevice>,
    pub security: SecurityInfo,
    pub combo: HardwareCombo,
    #[serde(default)]
    pub displays: Vec<DisplayMonitorInfo>,
}

pub fn compute_hardware_combo(
    cpu: &CpuInfo,
    graphics: &GraphicsSubsystemInfo,
    power: &PowerChassisInfo,
    security: &SecurityInfo,
) -> HardwareCombo {
    let primary_gpu_vendor = graphics
        .adapters
        .iter()
        .find(|g| !g.is_integrated)
        .or_else(|| graphics.adapters.first())
        .map(|g| g.vendor)
        .unwrap_or(GpuVendor::Unknown);

    let mut active_guards = Vec::new();
    if power.laptop_shield_active {
        active_guards.push("laptop_shield".to_string());
    }
    if cpu.ryzen_x3d_protection_active {
        active_guards.push("ryzen_x3d".to_string());
    }
    if cpu.is_hybrid {
        active_guards.push("intel_hybrid".to_string());
    }
    if security.vanguard_detected || security.faceit_detected {
        active_guards.push("anticheat_hvci".to_string());
    }

    let (combo_key, title_es, title_en, mut rec_es, mut rec_en) =
        match (cpu.vendor, primary_gpu_vendor) {
            (CpuVendor::Intel, GpuVendor::Nvidia) => (
                "intel_nvidia",
                "Intel CPU + NVIDIA GPU",
                "Intel CPU + NVIDIA GPU",
                vec![
                    "Preservar Thread Director (si es híbrida) + HAGS ON + MPO Smart Fix".into(),
                    "Desactivar telemetría NVIDIA manteniendo Control Panel".into(),
                ],
                vec![
                    "Preserve Thread Director (if hybrid) + HAGS ON + MPO Smart Fix".into(),
                    "Disable NVIDIA telemetry while preserving Control Panel".into(),
                ],
            ),
            (CpuVendor::Intel, GpuVendor::Amd) => (
                "intel_amd",
                "Intel CPU + AMD Radeon GPU",
                "Intel CPU + AMD Radeon GPU",
                vec![
                    "Bloqueo de Drivers en Windows Update (protege Adrenalin)".into(),
                    "ULPS OFF en escritorio + MPO inteligente + Thread Director".into(),
                ],
                vec![
                    "Block GPU Drivers via Windows Update (protects Adrenalin)".into(),
                    "ULPS OFF on desktop + Smart MPO + Thread Director".into(),
                ],
            ),
            (CpuVendor::Intel, GpuVendor::Intel) => (
                "intel_arc",
                "Intel CPU + Intel Arc / Iris",
                "Intel CPU + Intel Arc / Iris",
                vec![
                    "Verificar Resizable BAR + mantener PCIe ASPM L1 en Arc".into(),
                    "Opción de desactivar DPST si es gráfica integrada Intel".into(),
                ],
                vec![
                    "Verify Resizable BAR + keep PCIe ASPM L1 enabled on Arc".into(),
                    "DPST disable available for Intel integrated graphics".into(),
                ],
            ),
            (CpuVendor::Amd, GpuVendor::Nvidia) => (
                "amd_nvidia",
                "AMD Ryzen + NVIDIA GPU",
                "AMD Ryzen + NVIDIA GPU",
                vec![
                    "HAGS ON + MPO Smart Fix + bloqueo de telemetría NVIDIA".into(),
                    "Mantener Game Mode activo y sinérgico con scheduler AMD".into(),
                ],
                vec![
                    "HAGS ON + MPO Smart Fix + NVIDIA telemetry removal".into(),
                    "Keep Game Mode active for AMD scheduler synergy".into(),
                ],
            ),
            (CpuVendor::Amd, GpuVendor::Amd) => (
                "amd_amd",
                "AMD Ryzen + AMD Radeon GPU",
                "AMD Ryzen + AMD Radeon GPU",
                vec![
                    "Bloqueo estricto de Drivers en Windows Update (evita conflicto chipset/Adrenalin)".into(),
                    "ULPS OFF en escritorio + verificación SAM / ReBAR".into(),
                ],
                vec![
                    "Strict Windows Update GPU driver block (prevents chipset/Adrenalin conflict)".into(),
                    "ULPS OFF on desktop + SAM / ReBAR check".into(),
                ],
            ),
            (CpuVendor::Amd, GpuVendor::Intel) => (
                "amd_intel",
                "AMD Ryzen + Intel Arc GPU",
                "AMD Ryzen + Intel Arc GPU",
                vec![
                    "Verificar Resizable BAR/SAM + excepción PCIe ASPM".into(),
                    "Bloqueo de drivers en Windows Update".into(),
                ],
                vec![
                    "Verify Resizable BAR/SAM + PCIe ASPM exception".into(),
                    "Block GPU drivers via Windows Update".into(),
                ],
            ),
            _ => (
                "generic",
                "Plataforma Estándar Detectada",
                "Standard Platform Detected",
                vec!["Optimización general segura de Windows 10/11".into()],
                vec!["Safe general Windows 10/11 optimization".into()],
            ),
        };

    if cpu.ryzen_x3d_protection_active {
        rec_es.insert(0, "Protección Ryzen X3D: Xbox Game Bar y Game Mode protegidos".into());
        rec_en.insert(0, "Ryzen X3D Protection: Xbox Game Bar & Game Mode locked ON".into());
    }
    if power.form_factor == FormFactor::Laptop {
        rec_es.push("Escudo Laptop: bloqueo de Ultimate Performance y Power Throttling OFF".into());
        rec_en.push("Laptop Shield: Ultimate Performance & Power Throttling OFF blocked".into());
    }

    HardwareCombo {
        combo_key: combo_key.to_string(),
        title_es: title_es.to_string(),
        title_en: title_en.to_string(),
        recommendations_es: rec_es,
        recommendations_en: rec_en,
        active_guards,
    }
}

pub fn probe_system() -> SystemProfile {
    let os = probe_os();
    let cpu = probe_cpu();
    let graphics = probe_gpus();
    let memory = probe_memory();
    let power = probe_power_chassis();
    let battery_health = probe_battery_health(power.has_battery);
    let security = probe_security();
    let combo = compute_hardware_combo(&cpu, &graphics, &power, &security);
    let displays = probe_displays();

    SystemProfile {
        os,
        cpu,
        graphics,
        memory,
        power,
        battery_health,
        // MSI PCI devices are loaded on demand by HardwareView to keep startup fast
        msi_devices: Vec::new(),
        security,
        combo,
        displays,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpu::{classify_ryzen_x3d, RyzenX3dTier};
    use memory::{classify_channel_mode, parse_smbios_memory_dimms, MemoryChannelMode};
    use os::{classify_os_family, detect_is_ltsc, OsFamily};
    use power_chassis::{is_portable_chassis_type, parse_smbios_chassis_type};

    fn build_synthetic_rsmb(structures: Vec<Vec<u8>>) -> Vec<u8> {
        let mut table = Vec::new();
        for mut s in structures {
            table.append(&mut s);
            // Double null string terminator
            table.push(0);
            table.push(0);
        }
        // End-of-table Type 127
        table.extend_from_slice(&[127, 4, 0, 0, 0, 0]);

        let mut raw = vec![0, 3, 2, 0];
        raw.extend_from_slice(&(table.len() as u32).to_le_bytes());
        raw.extend_from_slice(&table);
        raw
    }

    #[test]
    fn smbios_parses_chassis_and_dual_channel_dimms() {
        // Type 3 (len 6, chassis_type=10 Notebook at offset 5)
        let type3 = vec![3, 6, 0x01, 0x00, 0x00, 10];
        // Type 17 populated 16GB (size=0x4000 at offset 0x0C..0x0E)
        let mut dimm_a = vec![0u8; 0x10];
        dimm_a[0] = 17;
        dimm_a[1] = 0x10;
        dimm_a[0x0C..0x0E].copy_from_slice(&0x4000u16.to_le_bytes());
        // Type 17 empty slot (size=0)
        let mut dimm_empty = vec![0u8; 0x10];
        dimm_empty[0] = 17;
        dimm_empty[1] = 0x10;

        let raw = build_synthetic_rsmb(vec![type3, dimm_a.clone(), dimm_a, dimm_empty]);
        let chassis = parse_smbios_chassis_type(&raw).unwrap();
        assert_eq!(chassis, 10);
        assert!(is_portable_chassis_type(chassis));

        let (slots, populated) = parse_smbios_memory_dimms(&raw);
        assert_eq!(slots, 3);
        assert_eq!(populated, 2);
        assert_eq!(classify_channel_mode(populated), MemoryChannelMode::DualChannel);
    }

    #[test]
    fn ryzen_x3d_classification() {
        assert_eq!(
            classify_ryzen_x3d("AMD Ryzen 9 7950X3D 16-Core Processor", 16),
            RyzenX3dTier::DualCcdX3d
        );
        assert_eq!(
            classify_ryzen_x3d("AMD Ryzen 7 7800X3D 8-Core Processor", 8),
            RyzenX3dTier::SingleCcdX3d
        );
        assert_eq!(
            classify_ryzen_x3d("AMD Ryzen 5 7600 6-Core Processor", 6),
            RyzenX3dTier::None
        );
    }

    #[test]
    fn os_family_and_ltsc_classification() {
        assert_eq!(classify_os_family(10, 19044), OsFamily::Windows10);
        assert_eq!(classify_os_family(10, 22631), OsFamily::Windows11);
        assert_eq!(classify_os_family(10, 26100), OsFamily::Windows11);
        assert!(detect_is_ltsc("Windows 10 IoT Enterprise LTSC 2021", "IoTEnterpriseS"));
        assert!(!detect_is_ltsc("Windows 11 Pro", "Professional"));
    }

    #[test]
    fn probe_system_smoke() {
        let sys = probe_system();
        assert!(sys.os.build > 0);
        assert!(sys.cpu.logical_cores >= 1);
        assert!(sys.memory.total_gb > 0.0);
        println!("OS: {:?} build {}.{} (LTSC={})", sys.os.family, sys.os.build, sys.os.ubr, sys.os.is_ltsc);
        println!("CPU: {} ({:?}, hybrid={}, P={}, E={}, X3D={:?})", sys.cpu.brand, sys.cpu.vendor, sys.cpu.is_hybrid, sys.cpu.p_cores, sys.cpu.e_cores, sys.cpu.x3d_tier);
        println!("GPUs: {:?}", sys.graphics.adapters);
        println!("ReBAR: {:?} ({:?} MB)", sys.graphics.rebar_status, sys.graphics.rebar_bar_mb);
        println!("Memory: {:.1} GB ({:?}, {}/{})", sys.memory.total_gb, sys.memory.channel_mode, sys.memory.populated_dimms, sys.memory.total_slots);
        println!("Chassis: {:?}, laptop_shield={}, battery={:?}%", sys.power.form_factor, sys.power.laptop_shield_active, sys.power.battery_percent);
        println!("Combo: {} | guards={:?}", sys.combo.combo_key, sys.combo.active_guards);
    }

    #[test]
    fn deterministic_fuzz_smbios_parsers_never_panic() {
        let mut seed: u64 = 0x5EED_CAFE_BEEF_1234;
        let mut next_u64 = || -> u64 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        for iter in 0..2000usize {
            let len = match iter {
                0..=20 => iter,
                _ => (next_u64() as usize) % 512,
            };
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = (next_u64() & 0xFF) as u8;
            }
            if iter % 3 == 0 && len >= 12 {
                buf[4..8].copy_from_slice(&((len - 8) as u32).to_le_bytes());
                buf[8] = if iter % 2 == 0 { 17 } else { 3 };
                buf[9] = ((next_u64() as u8) % 32).max(1);
            }
            let _ = parse_smbios_chassis_type(&buf);
            let _ = parse_smbios_memory_dimms(&buf);
        }
    }

    #[test]
    fn parse_cm_resource_list_detects_rebar_8gb_and_256mb_and_fuzz() {
        // Synthetic CM_RESOURCE_LIST with 1 descriptor: Type=0x07 (Large Memory), Flags=0x0284 (8-bit shift), RawLen=0x2000000 -> 8192 MB
        let mut raw_8gb = vec![0u8; 40];
        raw_8gb[0..4].copy_from_slice(&1u32.to_le_bytes()); // FullCount
        raw_8gb[16..20].copy_from_slice(&1u32.to_le_bytes()); // PartialCount
        raw_8gb[20] = 0x07; // CmResourceTypeMemoryLarge
        raw_8gb[22..24].copy_from_slice(&0x0284u16.to_le_bytes()); // Shift by 8
        raw_8gb[32..36].copy_from_slice(&0x0200_0000u32.to_le_bytes()); // 0x2000000 << 8 = 8 GiB
        assert_eq!(gpu::parse_cm_resource_list_max_bar_mb(&raw_8gb), Some(8192));

        // Non-ReBAR 256 MB standard BAR: Type=0x03 (Memory), RawLen=256 MiB
        let mut raw_256mb = vec![0u8; 40];
        raw_256mb[0..4].copy_from_slice(&1u32.to_le_bytes());
        raw_256mb[16..20].copy_from_slice(&1u32.to_le_bytes());
        raw_256mb[20] = 0x03;
        raw_256mb[32..36].copy_from_slice(&(256u32 * 1024 * 1024).to_le_bytes());
        assert_eq!(gpu::parse_cm_resource_list_max_bar_mb(&raw_256mb), Some(256));

        // Corrupt/arbitrary lengths never panic
        for len in 0..100usize {
            let buf = vec![0xFFu8; len];
            let _ = gpu::parse_cm_resource_list_max_bar_mb(&buf);
        }
    }

    #[test]
    fn ola2_hardware_probe_regressions() {
        assert!(!gpu::classify_is_integrated(
            gpu::GpuVendor::Amd,
            "AMD Radeon RX Vega 64",
            8192
        ));
        assert!(gpu::classify_is_integrated(
            gpu::GpuVendor::Amd,
            "AMD Radeon(TM) Vega 8 Graphics",
            512
        ));

        assert!(power_chassis::is_portable_chassis_type(11));
        assert_eq!(
            power_chassis::classify_form_factor(true, Some(3)),
            power_chassis::FormFactor::Desktop
        );
        assert_eq!(
            power_chassis::classify_form_factor(true, None),
            power_chassis::FormFactor::Laptop
        );

        assert_eq!(
            battery::parse_battery_wmi_json(
                r#"{"designed":4294967295,"full":0,"rate":-2147483648,"cycles":4294967295}"#
            ),
            (None, None, None, None)
        );
        assert_eq!(
            battery::parse_battery_wmi_json(
                r#"{"designed":50000,"full":45000,"rate":12000,"cycles":42}"#
            ),
            (Some(50000), Some(45000), Some(12000), Some(42))
        );

        let mut dimm_64gb = vec![0u8; 0x20];
        dimm_64gb[0] = 17;
        dimm_64gb[1] = 0x20;
        dimm_64gb[0x0C..0x0E].copy_from_slice(&0x7FFFu16.to_le_bytes());
        dimm_64gb[0x1C..0x20].copy_from_slice(&65536u32.to_le_bytes());
        let raw_ext = build_synthetic_rsmb(vec![dimm_64gb]);
        assert_eq!(parse_smbios_memory_dimms(&raw_ext), (1, 1));

        let mut collector = telemetry::LiveTelemetryCollector::new();
        let snap = collector.sample();
        assert!(snap.ram_total_gb > 0.0);
        assert!(snap.cpu_usage_percent >= 0.0 && snap.cpu_usage_percent <= 100.0);

        // Phase 2 hardware-probe unit tests: RAM XMP SMBIOS, process guards, endpoint GUIDs
        let mut dimm_ddr4_slow = vec![0u8; 0x22];
        dimm_ddr4_slow[0] = 17;
        dimm_ddr4_slow[1] = 0x22;
        dimm_ddr4_slow[0x0C..0x0E].copy_from_slice(&0x4000u16.to_le_bytes());
        dimm_ddr4_slow[0x12] = 0x1A; // DDR4
        dimm_ddr4_slow[0x15..0x17].copy_from_slice(&3600u16.to_le_bytes());
        dimm_ddr4_slow[0x20..0x22].copy_from_slice(&2133u16.to_le_bytes());
        let raw_slow = build_synthetic_rsmb(vec![dimm_ddr4_slow]);
        let details_slow = memory::parse_smbios_memory_details(&raw_slow);
        assert_eq!(details_slow.memory_type, "DDR4");
        assert_eq!(details_slow.rated_speed_mhz, Some(3600));
        assert_eq!(details_slow.configured_speed_mhz, Some(2133));
        assert!(details_slow.xmp_likely_disabled);

        let mut dimm_ddr5_ok = vec![0u8; 0x22];
        dimm_ddr5_ok[0] = 17;
        dimm_ddr5_ok[1] = 0x22;
        dimm_ddr5_ok[0x0C..0x0E].copy_from_slice(&0x4000u16.to_le_bytes());
        dimm_ddr5_ok[0x12] = 0x22; // DDR5
        dimm_ddr5_ok[0x15..0x17].copy_from_slice(&6000u16.to_le_bytes());
        dimm_ddr5_ok[0x20..0x22].copy_from_slice(&6000u16.to_le_bytes());
        let raw_ok = build_synthetic_rsmb(vec![dimm_ddr5_ok]);
        let details_ok = memory::parse_smbios_memory_details(&raw_ok);
        assert_eq!(details_ok.memory_type, "DDR5");
        assert!(!details_ok.xmp_likely_disabled);

        assert!(telemetry::is_critical_process_name("svchost.exe"));
        assert!(telemetry::is_critical_process_name("MsMpEng.exe"));
        assert!(!telemetry::is_critical_process_name("spotify.exe"));
        assert!(telemetry::terminate_process_safe(4, true).is_err());

        assert!(display_audio::is_valid_endpoint_guid(
            "{01234567-89AB-CDEF-0123-456789ABCDEF}"
        ));
        assert!(!display_audio::is_valid_endpoint_guid("{invalid}; calc"));
    }
}
