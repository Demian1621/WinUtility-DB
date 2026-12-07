use crate::maintenance::MaintenanceActionResult;
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedTaskEntry {
    pub id: String,
    pub task_path: String,
    pub name_es: String,
    pub name_en: String,
    pub desc_es: String,
    pub desc_en: String,
    pub category: String,
    pub state: String,
    pub recommended_disabled: bool,
    pub protected_reason: Option<String>,
}

struct TaskDef {
    id: &'static str,
    task_path: &'static str,
    category: &'static str,
    recommended_disabled: bool,
    name_es: &'static str,
    name_en: &'static str,
    desc_es: &'static str,
    desc_en: &'static str,
}

const TASK_CATALOG: &[TaskDef] = &[
    TaskDef {
        id: "ms_compat_appraiser",
        task_path: r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Evaluador de Compatibilidad de Microsoft",
        name_en: "Microsoft Compatibility Appraiser",
        desc_es: "Escanea hardware y programas periódicamente para enviar telemetría de compatibilidad a Microsoft.",
        desc_en: "Periodically scans installed apps and telemetry for Windows compatibility.",
    },
    TaskDef {
        id: "program_data_updater",
        task_path: r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Actualizador de Datos de Programas (CEIP)",
        name_en: "Program Data Updater",
        desc_es: "Recopila telemetría del Programa de mejora de la experiencia del cliente (CEIP).",
        desc_en: "Collects Customer Experience Improvement Program usage telemetry.",
    },
    TaskDef {
        id: "startup_app_task",
        task_path: r"\Microsoft\Windows\Application Experience\StartupAppTask",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Auditoría de Apps al Inicio (App Experience)",
        name_en: "Startup App Telemetry Task",
        desc_es: "Registra métricas de impacto de programas de inicio para telemetría de Microsoft.",
        desc_en: "Logs startup impact telemetry for Microsoft Application Experience.",
    },
    TaskDef {
        id: "ceip_consolidator",
        task_path: r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Consolidador CEIP de Telemetría",
        name_en: "CEIP Consolidator",
        desc_es: "Agrupa datos del Programa de experiencia de usuario de Windows para subirlos.",
        desc_en: "Aggregates and uploads Customer Experience Improvement Program data.",
    },
    TaskDef {
        id: "ceip_usb",
        task_path: r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Telemetría USB (UsbCeip)",
        name_en: "USB Telemetry Collector (UsbCeip)",
        desc_es: "Recolecta estadísticas sobre dispositivos USB conectados.",
        desc_en: "Collects statistics about connected USB controllers and devices.",
    },
    TaskDef {
        id: "ceip_kernel",
        task_path: r"\Microsoft\Windows\Customer Experience Improvement Program\KernelCeipTask",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Telemetría Kernel CEIP",
        name_en: "Kernel CEIP Task",
        desc_es: "Recolecta información del kernel del sistema para CEIP.",
        desc_en: "Collects extra kernel diagnostic metrics for Microsoft CEIP.",
    },
    TaskDef {
        id: "disk_diag_collector",
        task_path: r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector",
        category: "diagnostics",
        recommended_disabled: true,
        name_es: "Recolector de Diagnóstico de Disco",
        name_en: "Windows Disk Diagnostic Data Collector",
        desc_es: "Reporta métricas generales de disco y S.M.A.R.T. hacia Microsoft.",
        desc_en: "Reports general disk and S.M.A.R.T. telemetry statistics to Microsoft.",
    },
    TaskDef {
        id: "feedback_dmclient",
        task_path: r"\Microsoft\Windows\Feedback\Siuf\DmClient",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Cliente de Comentarios SIUF (DmClient)",
        name_en: "Feedback Hub SIUF Client (DmClient)",
        desc_es: "Dispara encuestas de satisfacción y recolección de feedback del sistema.",
        desc_en: "Triggers Windows Feedback prompts and diagnostic survey uploads.",
    },
    TaskDef {
        id: "feedback_dmclient_download",
        task_path: r"\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload",
        category: "telemetry",
        recommended_disabled: true,
        name_es: "Descarga de Escenarios SIUF (Feedback)",
        name_en: "SIUF Feedback Scenario Downloader",
        desc_es: "Descarga configuraciones de encuestas de telemetría de Microsoft.",
        desc_en: "Downloads feedback survey trigger rules from Microsoft servers.",
    },
    TaskDef {
        id: "maps_toast",
        task_path: r"\Microsoft\Windows\Maps\MapsToastTask",
        category: "bloat",
        recommended_disabled: true,
        name_es: "Notificaciones de Windows Maps",
        name_en: "Windows Maps Toast Notification Task",
        desc_es: "Muestra notificaciones periódicas de la aplicación Microsoft Maps.",
        desc_en: "Triggers background notification prompts for Windows Maps.",
    },
    TaskDef {
        id: "maps_update",
        task_path: r"\Microsoft\Windows\Maps\MapsUpdateTask",
        category: "bloat",
        recommended_disabled: true,
        name_es: "Actualizador de Mapas Offline",
        name_en: "Windows Maps Offline Updater",
        desc_es: "Busca e instala actualizaciones de mapas en segundo plano aunque no uses Maps.",
        desc_en: "Checks for offline map downloads even when Maps is unused.",
    },
    TaskDef {
        id: "wer_queue_reporting",
        task_path: r"\Microsoft\Windows\Windows Error Reporting\QueueReporting",
        category: "diagnostics",
        recommended_disabled: true,
        name_es: "Cola de Reporte de Errores (WER)",
        name_en: "Windows Error Reporting Queue",
        desc_es: "Sube informes de fallos acumulados a servidores de diagnóstico de Microsoft.",
        desc_en: "Uploads queued application crash dumps to Microsoft servers.",
    },
    TaskDef {
        id: "autochk_proxy",
        task_path: r"\Microsoft\Windows\Autochk\Proxy",
        category: "diagnostics",
        recommended_disabled: true,
        name_es: "Telemetría Autochk Proxy (SQM)",
        name_en: "Autochk SQM Telemetry Proxy",
        desc_es: "Recopila y reporta estadísticas de ejecución de comprobación de disco al arrancar.",
        desc_en: "Collects and uploads boot-time disk check SQM telemetry data.",
    },
    TaskDef {
        id: "xbl_game_save_task",
        task_path: r"\Microsoft\Windows\XblGameSave\XblGameSaveTask",
        category: "xbox",
        recommended_disabled: false,
        name_es: "Sincronización Xbox Live Game Save",
        name_en: "Xbox Live Game Save Task",
        desc_es: "Sincroniza partidas de Xbox/Game Pass y apoya la infraestructura Game Bar (protegida en Ryzen X3D).",
        desc_en: "Syncs Xbox/Game Pass cloud saves and supports Game Bar infrastructure (protected on Ryzen X3D).",
    },
];

fn query_task_states() -> HashMap<String, String> {
    let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$items = @()
try {
    $all = Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object {
        $_.TaskPath -like '\Microsoft\Windows\Application Experience\*' -or
        $_.TaskPath -like '\Microsoft\Windows\Customer Experience Improvement Program\*' -or
        $_.TaskPath -like '\Microsoft\Windows\DiskDiagnostic\*' -or
        $_.TaskPath -like '\Microsoft\Windows\Feedback\Siuf\*' -or
        $_.TaskPath -like '\Microsoft\Windows\Maps\*' -or
        $_.TaskPath -like '\Microsoft\Windows\Windows Error Reporting\*' -or
        $_.TaskPath -like '\Microsoft\Windows\Autochk\*' -or
        $_.TaskPath -like '\Microsoft\Windows\XblGameSave\*'
    }
    foreach ($t in @($all)) {
        $full = ($t.TaskPath + $t.TaskName)
        $items += [PSCustomObject]@{ path = [string]$full; state = ([string]$t.State).ToLowerInvariant() }
    }
} catch {}
@($items) | ConvertTo-Json -Compress
"#;

    let mut map = HashMap::new();
    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return map;
    };
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() || raw == "[]" {
        return map;
    }
    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
        let rows: Vec<&Value> = match &val {
            Value::Array(arr) => arr.iter().collect(),
            obj @ Value::Object(_) => vec![obj],
            _ => Vec::new(),
        };
        for row in rows {
            if let (Some(path), Some(state)) = (
                row.get("path").and_then(|v| v.as_str()),
                row.get("state").and_then(|v| v.as_str()),
            ) {
                map.insert(path.to_ascii_lowercase(), state.to_string());
            }
        }
    }
    map
}

pub fn list_managed_tasks(system: &SystemProfile) -> Vec<ManagedTaskEntry> {
    let states = query_task_states();
    TASK_CATALOG
        .iter()
        .map(|def| {
            let state = states
                .get(&def.task_path.to_ascii_lowercase())
                .cloned()
                .unwrap_or_else(|| "not_found".to_string());
            let protected_reason =
                if def.category == "xbox" && system.cpu.ryzen_x3d_protection_active {
                    Some("Ryzen X3D Dual-CCD: Xbox/Game Bar infrastructure protected.".into())
                } else {
                    None
                };
            ManagedTaskEntry {
                id: def.id.to_string(),
                task_path: def.task_path.to_string(),
                name_es: def.name_es.to_string(),
                name_en: def.name_en.to_string(),
                desc_es: def.desc_es.to_string(),
                desc_en: def.desc_en.to_string(),
                category: def.category.to_string(),
                state,
                recommended_disabled: def.recommended_disabled,
                protected_reason,
            }
        })
        .collect()
}

pub fn set_managed_task_enabled(
    task_id: &str,
    enable: bool,
    system: &SystemProfile,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    let def = TASK_CATALOG
        .iter()
        .find(|d| d.id == task_id)
        .ok_or_else(|| format!("Task '{}' is outside the curated safety catalog.", task_id))?;

    if !enable && def.category == "xbox" && system.cpu.ryzen_x3d_protection_active {
        return Err(
            "Ryzen X3D Dual-CCD Guard: Xbox scheduled tasks cannot be disabled on this CPU."
                .into(),
        );
    }

    let flag = if enable { "/ENABLE" } else { "/DISABLE" };
    let verb = if enable { "enabled" } else { "disabled" };

    if dry_run {
        return Ok(MaintenanceActionResult {
            action_id: format!("task_{}", def.id),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Would set task '{}' -> {}", def.task_path, verb),
            logs: vec![format!("[DRY-RUN] schtasks /Change /TN \"{}\" {}", def.task_path, flag)],
        });
    }

    let out = Command::new("schtasks.exe")
        .args(["/Change", "/TN", def.task_path, flag])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed executing schtasks.exe: {}", e))?;

    if out.status.success() {
        Ok(MaintenanceActionResult {
            action_id: format!("task_{}", def.id),
            dry_run: false,
            success: true,
            summary: format!("Task '{}' is now {}", def.id, verb),
            logs: vec![format!("schtasks /Change /TN \"{}\" {} -> OK", def.task_path, flag)],
        })
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(format!(
            "schtasks {} failed (Administrator privileges may be required): {} {}",
            def.task_path, stdout, stderr
        ))
    }
}

pub fn apply_recommended_tasks_preset(
    system: &SystemProfile,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    let tasks = list_managed_tasks(system);
    let mut logs = Vec::new();
    let mut changed = 0usize;

    for t in tasks {
        if !t.recommended_disabled || t.protected_reason.is_some() {
            continue;
        }
        if t.state == "not_found" || t.state == "disabled" {
            continue;
        }
        let step = set_managed_task_enabled(&t.id, false, system, dry_run)?;
        changed += 1;
        logs.extend(step.logs);
    }

    let prefix = if dry_run { "[DRY-RUN] " } else { "" };
    Ok(MaintenanceActionResult {
        action_id: "tasks_recommended_preset".into(),
        dry_run,
        success: true,
        summary: format!(
            "{}Applied safe telemetry tasks preset ({} tasks targeted)",
            prefix, changed
        ),
        logs,
    })
}
