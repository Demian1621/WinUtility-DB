use serde::{Deserialize, Serialize};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PciDeviceKind {
    Gpu,
    Network,
    Usb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PciMsiDevice {
    pub name: String,
    pub kind: PciDeviceKind,
    pub reg_path: String,
    pub msi_supported: Option<bool>,
}

fn classify_pci_class_guid(guid: &str) -> Option<PciDeviceKind> {
    let lower = guid.to_ascii_lowercase();
    if lower.contains("{4d36e968-e325-11ce-bfc1-08002be10318}") {
        Some(PciDeviceKind::Gpu)
    } else if lower.contains("{4d36e972-e325-11ce-bfc1-08002be10318}") {
        Some(PciDeviceKind::Network)
    } else if lower.contains("{36fc9e60-c465-11cf-8056-444553540000}") {
        Some(PciDeviceKind::Usb)
    } else {
        None
    }
}

fn clean_device_name(raw: &str) -> String {
    // DeviceDesc often has "@inf_name.inf,%string%;Readable Name" format
    if let Some((_, tail)) = raw.rsplit_once(';') {
        tail.trim().to_string()
    } else {
        raw.trim().to_string()
    }
}

pub fn probe_msi_devices() -> Vec<PciMsiDevice> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let pci_root = match hklm.open_subkey("SYSTEM\\CurrentControlSet\\Enum\\PCI") {
        Ok(k) => k,
        Err(_) => return Vec::new(),
    };

    let mut devices = Vec::new();
    for dev_id in pci_root.enum_keys().flatten() {
        let Ok(dev_key) = pci_root.open_subkey(&dev_id) else {
            continue;
        };
        for inst_id in dev_key.enum_keys().flatten() {
            let Ok(inst_key) = dev_key.open_subkey(&inst_id) else {
                continue;
            };
            // Filter out phantom/disconnected historical PCI devices lacking an active Control subkey
            if inst_key.open_subkey("Control").is_err() {
                continue;
            }
            let class_guid: String = inst_key.get_value("ClassGUID").unwrap_or_default();
            let Some(kind) = classify_pci_class_guid(&class_guid) else {
                continue;
            };

            let msi_rel = format!(
                "SYSTEM\\CurrentControlSet\\Enum\\PCI\\{}\\{}\\Device Parameters\\Interrupt Management\\MessageSignaledInterruptProperties",
                dev_id, inst_id
            );
            let Ok(msi_key) = hklm.open_subkey(&msi_rel) else {
                continue;
            };

            let friendly: String = inst_key
                .get_value("FriendlyName")
                .or_else(|_| inst_key.get_value("DeviceDesc"))
                .unwrap_or_else(|_| dev_id.clone());
            let msi_supported = msi_key
                .get_value::<u32, _>("MSISupported")
                .ok()
                .map(|v| v != 0);

            devices.push(PciMsiDevice {
                name: clean_device_name(&friendly),
                kind,
                reg_path: msi_rel,
                msi_supported,
            });
        }
    }

    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}
