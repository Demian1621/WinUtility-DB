use crate::backends::{ServiceBackend, WindowsServiceBackend};
use crate::executor::{ApplyResult, ExecutionStepLog};
use crate::manifest::ServiceStartup;
use crate::snapshot::{save_snapshot, SessionSnapshot, SnapshotEntry};
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedServiceEntry {
    pub name: String,
    pub display_name_es: String,
    pub display_name_en: String,
    pub desc_es: String,
    pub desc_en: String,
    pub category: String,
    pub startup: String,
    pub running: bool,
    pub recommended_startup: String,
    pub protected_reason: Option<String>,
}

struct ManagedServiceDef {
    name: &'static str,
    category: &'static str,
    recommended_startup: &'static str,
    display_es: &'static str,
    display_en: &'static str,
    desc_es: &'static str,
    desc_en: &'static str,
}

const CATALOG: &[ManagedServiceDef] = &[
    ManagedServiceDef {
        name: "DiagTrack",
        category: "telemetry",
        recommended_startup: "disabled",
        display_es: "Telemetría y Experiencias de Usuario",
        display_en: "Connected User Experiences and Telemetry",
        desc_es: "Envía diagnósticos de uso a Microsoft.",
        desc_en: "Streams usage diagnostics and telemetry to Microsoft.",
    },
    ManagedServiceDef {
        name: "dmwappushservice",
        category: "telemetry",
        recommended_startup: "disabled",
        display_es: "Enrutamiento Push WAP",
        display_en: "WAP Push Message Routing Service",
        desc_es: "Reenvía mensajes push usados en MDM y telemetría.",
        desc_en: "Routes MDM and telemetry push messages.",
    },
    ManagedServiceDef {
        name: "WerSvc",
        category: "telemetry",
        recommended_startup: "manual",
        display_es: "Informe de Errores de Windows (WER)",
        display_en: "Windows Error Reporting Service",
        desc_es: "Recopila y envía volcados tras cierres de aplicaciones.",
        desc_en: "Collects and uploads crash reports after app failures.",
    },
    ManagedServiceDef {
        name: "diagnosticshub.standardcollector.service",
        category: "telemetry",
        recommended_startup: "manual",
        display_es: "Recopilador Estándar de Diagnóstico",
        display_en: "Microsoft Diagnostics Hub Collector",
        desc_es: "Recolecta trazas ETW en segundo plano para perfiladores.",
        desc_en: "Collects background ETW traces for profiling tools.",
    },
    ManagedServiceDef {
        name: "PcaSvc",
        category: "telemetry",
        recommended_startup: "manual",
        display_es: "Asistente de Compatibilidad de Programas",
        display_en: "Program Compatibility Assistant",
        desc_es: "Monitorea ejecutables antiguos para sugerir compatibilidad.",
        desc_en: "Monitors legacy binaries for compatibility warnings.",
    },
    ManagedServiceDef {
        name: "Spooler",
        category: "printing",
        recommended_startup: "manual",
        display_es: "Cola de Impresión (Print Spooler)",
        display_en: "Print Spooler",
        desc_es: "Necesario para impresoras físicas o PDF nativo; seguro deshabilitar si no imprimís.",
        desc_en: "Required for physical printers or native Print-to-PDF; safe to disable if unused.",
    },
    ManagedServiceDef {
        name: "Fax",
        category: "printing",
        recommended_startup: "disabled",
        display_es: "Servicio de Fax",
        display_en: "Windows Fax Service",
        desc_es: "Soporte heredado de módem y fax.",
        desc_en: "Legacy modem and fax hardware support.",
    },
    ManagedServiceDef {
        name: "stisvc",
        category: "printing",
        recommended_startup: "manual",
        display_es: "Adquisición de Imágenes (Escáner WIA)",
        display_en: "Windows Image Acquisition (WIA)",
        desc_es: "Captura de documentos para escáneres y cámaras TWAIN/WIA.",
        desc_en: "Handles image acquisition from dedicated document scanners.",
    },
    ManagedServiceDef {
        name: "bthserv",
        category: "bluetooth",
        recommended_startup: "manual",
        display_es: "Servicio de Compatibilidad Bluetooth",
        display_en: "Bluetooth Support Service",
        desc_es: "Necesario solo si usás auriculares, mandos o teclados Bluetooth.",
        desc_en: "Required only when pairing Bluetooth audio, controllers, or peripherals.",
    },
    ManagedServiceDef {
        name: "BTAGService",
        category: "bluetooth",
        recommended_startup: "manual",
        display_es: "Puerta de Enlace de Audio Bluetooth",
        display_en: "Bluetooth Audio Gateway Service",
        desc_es: "Soporte de perfil manos libres/micrófono Bluetooth.",
        desc_en: "Hands-free audio gateway for Bluetooth headsets.",
    },
    ManagedServiceDef {
        name: "PhoneSvc",
        category: "bluetooth",
        recommended_startup: "manual",
        display_es: "Servicio de Telefonía",
        display_en: "Phone Service",
        desc_es: "Administra estados de telefonía en el dispositivo.",
        desc_en: "Manages telephony state for phone/SIM hardware.",
    },
    ManagedServiceDef {
        name: "XblAuthManager",
        category: "xbox",
        recommended_startup: "manual",
        display_es: "Administrador de Autenticación Xbox Live",
        display_en: "Xbox Live Auth Manager",
        desc_es: "Necesario para Game Pass, logros Xbox y Ryzen X3D Game Bar.",
        desc_en: "Required for Game Pass, Xbox sign-in, and Ryzen X3D Game Bar.",
    },
    ManagedServiceDef {
        name: "XblGameSave",
        category: "xbox",
        recommended_startup: "manual",
        display_es: "Partidas Guardadas Xbox Live",
        display_en: "Xbox Live Game Save",
        desc_es: "Sincroniza partidas en la nube de juegos Microsoft Store/Game Pass.",
        desc_en: "Syncs cloud save data for Microsoft Store / Game Pass titles.",
    },
    ManagedServiceDef {
        name: "XboxGipSvc",
        category: "xbox",
        recommended_startup: "manual",
        display_es: "Protocolo de Accesorios Xbox (GIP)",
        display_en: "Xbox Accessory Management Service",
        desc_es: "Gestiona mandos Xbox inalámbricos y adaptadores oficiales.",
        desc_en: "Handles Xbox wireless controllers and official dongles.",
    },
    ManagedServiceDef {
        name: "XboxNetApiSvc",
        category: "xbox",
        recommended_startup: "manual",
        display_es: "Servicio de Red Xbox Live",
        display_en: "Xbox Live Networking Service",
        desc_es: "Teredo / red multijugador para juegos Xbox y Game Pass.",
        desc_en: "Multiplayer networking helper for Xbox / Game Pass games.",
    },
    ManagedServiceDef {
        name: "RemoteRegistry",
        category: "remote_misc",
        recommended_startup: "disabled",
        display_es: "Registro Remoto",
        display_en: "Remote Registry",
        desc_es: "Permite editar el registro remotamente en red; recomendable apagado.",
        desc_en: "Allows remote network edits to Registry; recommended disabled.",
    },
    ManagedServiceDef {
        name: "MapsBroker",
        category: "remote_misc",
        recommended_startup: "manual",
        display_es: "Administrador de Mapas Descargados",
        display_en: "Downloaded Maps Manager",
        desc_es: "Descarga mapas offline de la app Mapas de Windows.",
        desc_en: "Background service for offline Windows Maps.",
    },
    ManagedServiceDef {
        name: "SysMain",
        category: "remote_misc",
        recommended_startup: "manual",
        display_es: "SysMain (Superfetch)",
        display_en: "SysMain (Superfetch)",
        desc_es: "Precarga apps en RAM; prescindible en NVMe rápidos.",
        desc_en: "Preloads frequent apps into RAM; optional on fast NVMe SSDs.",
    },
    ManagedServiceDef {
        name: "WSearch",
        category: "remote_misc",
        recommended_startup: "manual",
        display_es: "Windows Search (Indexación)",
        display_en: "Windows Search Indexer",
        desc_es: "Indexa discos en segundo plano; apagar reduce lecturas/CPU si usás Everything.",
        desc_en: "Indexes drives in the background; safe to disable if using Everything.",
    },
    ManagedServiceDef {
        name: "WMPNetworkSvc",
        category: "remote_misc",
        recommended_startup: "disabled",
        display_es: "Uso Compartido de Red WMP",
        display_en: "Windows Media Player Network Sharing",
        desc_es: "Comparte bibliotecas DLNA de Windows Media Player en la LAN.",
        desc_en: "Shares legacy Windows Media Player DLNA libraries on LAN.",
    },
];

fn startup_str(s: ServiceStartup) -> &'static str {
    match s {
        ServiceStartup::Automatic => "automatic",
        ServiceStartup::Manual => "manual",
        ServiceStartup::Disabled => "disabled",
    }
}

fn is_service_running(name: &str) -> bool {
    let Ok(out) = Command::new("sc.exe")
        .args(["query", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_uppercase();
    text.contains("RUNNING") || text.contains(": 4 ")
}

pub fn list_managed_services(system: &SystemProfile) -> Vec<ManagedServiceEntry> {
    let backend = WindowsServiceBackend;
    CATALOG
        .iter()
        .map(|def| {
            let startup_opt = backend.get_startup(def.name).ok().flatten();
            let startup = startup_opt
                .map(|s| startup_str(s).to_string())
                .unwrap_or_else(|| "not_installed".to_string());
            let running = if startup_opt.is_some() {
                is_service_running(def.name)
            } else {
                false
            };
            let protected_reason =
                if def.category == "xbox" && system.cpu.ryzen_x3d_protection_active {
                    Some("Ryzen X3D Dual-CCD: Xbox/Game Bar infrastructure preserved.".to_string())
                } else {
                    None
                };

            ManagedServiceEntry {
                name: def.name.to_string(),
                display_name_es: def.display_es.to_string(),
                display_name_en: def.display_en.to_string(),
                desc_es: def.desc_es.to_string(),
                desc_en: def.desc_en.to_string(),
                category: def.category.to_string(),
                startup,
                running,
                recommended_startup: def.recommended_startup.to_string(),
                protected_reason,
            }
        })
        .collect()
}

pub fn set_managed_service_startup(
    service_name: &str,
    startup: ServiceStartup,
    system: &SystemProfile,
    dry_run: bool,
    backup_dir: &Path,
) -> Result<ApplyResult, String> {
    let def = CATALOG
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(service_name))
        .ok_or_else(|| format!("Service '{}' is outside the curated safety catalog.", service_name))?;

    if def.category == "xbox" && system.cpu.ryzen_x3d_protection_active {
        return Err(
            "Ryzen X3D Dual-CCD Guard: Xbox/Game Bar services cannot be disabled on this CPU."
                .to_string(),
        );
    }

    let backend = WindowsServiceBackend;
    let prev = backend.get_startup(def.name).map_err(|e| e.to_string())?;
    if prev.is_none() {
        return Err(format!("Service '{}' is not installed on this Windows edition.", def.name));
    }

    let summary_target = startup_str(startup);
    if dry_run {
        return Ok(ApplyResult {
            snapshot: None,
            backup_created: false,
            restore_point_created: false,
            restore_point_note: None,
            applied_count: 1,
            skipped_count: 0,
            logs: vec![ExecutionStepLog {
                tweak_id: format!("svc:{}", def.name),
                action_summary: format!("[DRY-RUN] Would set service {} -> {}", def.name, summary_target),
                success: true,
                dry_run: true,
            }],
        });
    }

    let entry = SnapshotEntry::Service {
        tweak_id: format!("svc:{}", def.name),
        service_name: def.name.to_string(),
        previous_startup: prev,
        new_startup: startup,
    };
    let snap = SessionSnapshot::new(
        format!("Service {} -> {}", def.name, summary_target),
        false,
        vec![format!("svc:{}", def.name)],
        vec![entry],
    );
    if let Err(err) = backend.set_startup(def.name, startup) {
        return Err(format!("Failed to set startup for '{}': {}", def.name, err));
    }
    save_snapshot(backup_dir, &snap).map_err(|e| e.to_string())?;

    Ok(ApplyResult {
        snapshot: Some(snap),
        backup_created: true,
        restore_point_created: false,
        restore_point_note: None,
        applied_count: 1,
        skipped_count: 0,
        logs: vec![ExecutionStepLog {
            tweak_id: format!("svc:{}", def.name),
            action_summary: format!("Set service {} -> {} (snapshot saved)", def.name, summary_target),
            success: true,
            dry_run: false,
        }],
    })
}

fn parse_startup_mode(s: &str) -> ServiceStartup {
    match s {
        "automatic" => ServiceStartup::Automatic,
        "disabled" => ServiceStartup::Disabled,
        _ => ServiceStartup::Manual,
    }
}

pub fn apply_recommended_services_preset(
    system: &SystemProfile,
    dry_run: bool,
    backup_dir: &Path,
) -> Result<ApplyResult, String> {
    let backend = WindowsServiceBackend;
    let mut entries = Vec::new();
    let mut logs = Vec::new();
    let mut tweak_ids = Vec::new();
    let mut skipped = 0usize;

    for def in CATALOG {
        if def.category == "xbox" && system.cpu.ryzen_x3d_protection_active {
            skipped += 1;
            continue;
        }
        let Ok(Some(prev)) = backend.get_startup(def.name) else {
            skipped += 1;
            continue;
        };
        let target = parse_startup_mode(def.recommended_startup);
        if prev == target {
            continue;
        }
        if dry_run {
            logs.push(ExecutionStepLog {
                tweak_id: format!("svc:{}", def.name),
                action_summary: format!(
                    "[DRY-RUN] Would set {} -> {}",
                    def.name, def.recommended_startup
                ),
                success: true,
                dry_run: true,
            });
        } else if let Err(err) = backend.set_startup(def.name, target) {
            logs.push(ExecutionStepLog {
                tweak_id: format!("svc:{}", def.name),
                action_summary: format!("Failed setting {} -> {}: {}", def.name, def.recommended_startup, err),
                success: false,
                dry_run: false,
            });
        } else {
            entries.push(SnapshotEntry::Service {
                tweak_id: format!("svc:{}", def.name),
                service_name: def.name.to_string(),
                previous_startup: Some(prev),
                new_startup: target,
            });
            tweak_ids.push(format!("svc:{}", def.name));
            logs.push(ExecutionStepLog {
                tweak_id: format!("svc:{}", def.name),
                action_summary: format!("Set {} -> {}", def.name, def.recommended_startup),
                success: true,
                dry_run: false,
            });
        }
    }

    let mut snapshot = None;
    let mut backup_created = false;
    if !dry_run && !entries.is_empty() {
        let snap = SessionSnapshot::new(
            format!("Recommended Services Preset ({} services)", entries.len()),
            false,
            tweak_ids,
            entries,
        );
        save_snapshot(backup_dir, &snap).map_err(|e| e.to_string())?;
        snapshot = Some(snap);
        backup_created = true;
    }

    let applied_count = logs.iter().filter(|l| l.success).count();
    Ok(ApplyResult {
        snapshot,
        backup_created,
        restore_point_created: false,
        restore_point_note: None,
        applied_count,
        skipped_count: skipped,
        logs,
    })
}
