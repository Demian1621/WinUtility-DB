use crate::file_ops::{
    clean_directory_contents, detect_running_browsers, empty_recycle_bin,
    is_windows_update_reboot_pending, query_recycle_bin, scan_directory_filtered, CleanDirStats,
};
use crate::manifest::{load_embedded_cleanup_manifest, expand_env_path, CleanupTargetDef, TargetI18nText};
use crate::service_guard::{ServiceControlBackend, ServiceRestoreGuard};
use chrono::Utc;
use hardware_probe::gpu::GpuVendor;
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupTargetScan {
    pub id: String,
    pub category: String,
    pub level: u8,
    pub risk_level: String,
    pub default_selected: bool,
    pub requires_admin: bool,
    pub requires_service_stop: Vec<String>,
    pub special_kind: Option<String>,
    pub i18n: HashMap<String, TargetI18nText>,
    pub bytes: u64,
    pub file_count: usize,
    pub resolved_paths: Vec<String>,
    pub blocked_reason: Option<String>,
    pub extra_note: Option<String>,
    pub running_browsers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupScanResult {
    pub targets: Vec<CleanupTargetScan>,
    pub total_level1_bytes: u64,
    pub total_level2_bytes: u64,
    pub total_level3_bytes: u64,
    pub running_browsers: Vec<String>,
    pub reboot_pending: bool,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupExecutionOptions {
    pub dry_run: bool,
    pub schedule_locked_on_reboot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupExecutionStep {
    pub target_id: String,
    pub dry_run: bool,
    pub success: bool,
    pub bytes_freed: u64,
    pub files_deleted: usize,
    pub skipped_locked: usize,
    pub skipped_recent: usize,
    pub scheduled_reboot: usize,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupExecutionReport {
    pub dry_run: bool,
    pub total_bytes_freed: u64,
    pub total_files_deleted: usize,
    pub total_skipped_locked: usize,
    pub total_scheduled_reboot: usize,
    pub executed_at: String,
    pub steps: Vec<CleanupExecutionStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupProgress {
    pub index: usize,
    pub total: usize,
    pub target_id: String,
    pub phase: String,
    pub success: Option<bool>,
    pub detail: String,
    pub dry_run: bool,
}

fn thumbnail_filter(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|s| {
            let l = s.to_ascii_lowercase();
            l.starts_with("thumbcache_") && l.ends_with(".db")
        })
        .unwrap_or(false)
}

fn browser_cache_paths() -> Vec<(String, PathBuf)> {
    let local = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));
    let mut out = Vec::new();

    let roaming = dirs::data_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"));
    let chromium_roots = [
        ("Chrome", local.join("Google").join("Chrome").join("User Data")),
        ("Edge", local.join("Microsoft").join("Edge").join("User Data")),
        ("Brave", local.join("BraveSoftware").join("Brave-Browser").join("User Data")),
        ("Vivaldi", local.join("Vivaldi").join("User Data")),
        ("Opera", roaming.join("Opera Software").join("Opera Stable")),
        ("Opera GX", roaming.join("Opera Software").join("Opera GX Stable")),
    ];
    for (label, base) in chromium_roots {
        if !base.exists() {
            continue;
        }
        // Opera puts Cache/ directly inside Opera Stable / Opera GX Stable as well as profile dirs
        for sub in [
            base.join("Cache"),
            base.join("Code Cache"),
            base.join("GPUCache"),
        ] {
            if sub.exists() {
                out.push((label.to_string(), sub));
            }
        }
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == "Default" || name.starts_with("Profile ") {
                    let prof = entry.path();
                    for sub in [
                        prof.join("Cache"),
                        prof.join("Code Cache"),
                        prof.join("GPUCache"),
                    ] {
                        if sub.exists() {
                            out.push((label.to_string(), sub));
                        }
                    }
                }
            }
        }
    }

    let gecko_roots = [
        ("Firefox", local.join("Mozilla").join("Firefox").join("Profiles")),
        ("Zen", local.join("zen").join("Profiles")),
        ("LibreWolf", local.join("LibreWolf").join("Profiles")),
    ];
    for (label, base) in gecko_roots {
        if !base.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.flatten() {
                let entries_dir = entry.path().join("cache2").join("entries");
                if entries_dir.exists() {
                    out.push((label.to_string(), entries_dir));
                }
            }
        }
    }

    out
}

pub fn heavy_app_cache_paths() -> Vec<(&'static str, PathBuf)> {
    let local = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));
    let roaming = dirs::data_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"));
    let candidates = [
        ("Discord", roaming.join("discord").join("Cache")),
        ("Discord", roaming.join("discord").join("Code Cache")),
        ("Discord", roaming.join("discord").join("GPUCache")),
        ("Spotify", local.join("Spotify").join("Browser").join("Cache")),
        ("Steam", PathBuf::from(r"C:\Program Files (x86)\Steam\config\htmlcache")),
        ("Steam", local.join("Steam").join("htmlcache")),
        ("Epic Games", local.join("EpicGamesLauncher").join("Saved").join("webcache")),
        ("Epic Games", local.join("EpicGamesLauncher").join("Saved").join("webcache_4430")),
        ("VS Code", roaming.join("Code").join("Cache")),
        ("VS Code", roaming.join("Code").join("CachedData")),
        ("VS Code", roaming.join("Code").join("GPUCache")),
    ];
    candidates.into_iter().filter(|(_, p)| p.exists()).collect()
}

fn detect_running_heavy_apps() -> Vec<String> {
    let Ok(mut sys) = sysinfo::System::new() else {
        return Vec::new();
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let targets = [
        ("discord.exe", "Discord"),
        ("vesktop.exe", "Discord"),
        ("spotify.exe", "Spotify"),
        ("steam.exe", "Steam"),
        ("steamwebhelper.exe", "Steam"),
        ("epicgameslauncher.exe", "Epic Games"),
        ("code.exe", "VS Code"),
    ];
    let mut running = Vec::new();
    for (exe, label) in targets {
        if sys
            .processes()
            .values()
            .any(|p| p.name().to_string_lossy().eq_ignore_ascii_case(exe))
            && !running.iter().any(|r| r == label)
        {
            running.push(label.to_string());
        }
    }
    running
}

fn dev_cache_paths() -> Vec<PathBuf> {
    let local = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));
    let roaming = dirs::data_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"));
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    let candidates = [
        local.join("npm-cache"),
        roaming.join("npm-cache"),
        local.join("pip").join("Cache"),
        home.join(".cargo").join("registry").join("cache"),
        local.join("NuGet").join("v3-cache"),
    ];
    candidates.into_iter().filter(|p| p.exists()).collect()
}

pub fn hardware_shader_paths(system: &SystemProfile) -> Vec<(&'static str, PathBuf)> {
    let local = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));
    let roaming = dirs::data_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"));
    let local_low = local
        .parent()
        .map(|p| p.join("LocalLow"))
        .unwrap_or_else(|| local.clone());

    let has_nvidia = system
        .graphics
        .adapters
        .iter()
        .any(|g| g.vendor == GpuVendor::Nvidia);
    let has_amd = system
        .graphics
        .adapters
        .iter()
        .any(|g| g.vendor == GpuVendor::Amd);
    let has_intel = system
        .graphics
        .adapters
        .iter()
        .any(|g| g.vendor == GpuVendor::Intel);

    let mut paths = vec![
        ("DirectX D3DSCache", local.join("D3DSCache")),
        ("Vulkan Shader Cache", local.join("VulkanCache")),
    ];

    if has_nvidia {
        paths.push(("NVIDIA DXCache", local.join("NVIDIA").join("DXCache")));
        paths.push(("NVIDIA GLCache", local.join("NVIDIA").join("GLCache")));
        paths.push((
            "NVIDIA ComputeCache",
            roaming.join("NVIDIA").join("ComputeCache"),
        ));
        paths.push((
            "NVIDIA PerDriver DXCache",
            local_low.join("NVIDIA").join("PerDriverVersion").join("DXCache"),
        ));
    }
    if has_amd {
        paths.push(("AMD DxCache", local.join("AMD").join("DxCache")));
        paths.push(("AMD DxcCache", local.join("AMD").join("DxcCache")));
        paths.push(("AMD GLCache", local.join("AMD").join("GLCache")));
        paths.push(("AMD VkCache", local.join("AMD").join("VkCache")));
    }
    if has_intel {
        paths.push(("Intel ShaderCache", local.join("Intel").join("ShaderCache")));
        paths.push(("Intel DXCache", local.join("Intel").join("DXCache")));
    }

    paths
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = Vec::<String>::new();
    let mut out = Vec::new();
    for p in paths {
        let norm = p
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        if !seen.contains(&norm) {
            seen.push(norm);
            out.push(p);
        }
    }
    out
}

fn scan_single_target(
    def: &CleanupTargetDef,
    system: &SystemProfile,
    running_browsers: &[String],
    running_heavy_apps: &[String],
    reboot_pending: bool,
) -> CleanupTargetScan {
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    let mut resolved = Vec::new();
    let mut blocked_reason = None;
    let mut extra_note = None;
    let mut active_browsers = Vec::new();

    match def.special_kind.as_deref() {
        Some("recycle_bin") => {
            let (b, items) = query_recycle_bin();
            total_bytes = b;
            total_files = items as usize;
            extra_note = Some(format!("{} items", items));
            resolved.push("Recycle Bin (Win32 Shell)".to_string());
        }
        Some("thumbnail_cache") => {
            for p in dedup_paths(def.paths.iter().map(|r| expand_env_path(r)).collect()) {
                resolved.push(p.display().to_string());
                let (b, f, _) = scan_directory_filtered(&p, def.min_age_hours, Some(&thumbnail_filter));
                total_bytes += b;
                total_files += f;
            }
        }
        Some("minidump") => {
            let mut newest: Option<String> = None;
            for p in dedup_paths(def.paths.iter().map(|r| expand_env_path(r)).collect()) {
                resolved.push(p.display().to_string());
                let (b, f, date_opt) = scan_directory_filtered(&p, def.min_age_hours, None);
                total_bytes += b;
                total_files += f;
                if let Some(cand) = date_opt {
                    if newest.as_ref().is_none_or(|cur| cand > *cur) {
                        newest = Some(cand);
                    }
                }
            }
            if let Some(d) = newest {
                extra_note = Some(format!("Last BSOD dump: {}", d));
            }
        }
        Some("win_update_cache") => {
            if reboot_pending {
                blocked_reason = Some("reboot_pending".to_string());
            }
            for p in dedup_paths(def.paths.iter().map(|r| expand_env_path(r)).collect()) {
                resolved.push(p.display().to_string());
                let (b, f, _) = scan_directory_filtered(&p, def.min_age_hours, None);
                total_bytes += b;
                total_files += f;
            }
        }
        Some("browsers_multi") => {
            let entries = browser_cache_paths();
            for (browser_label, path) in entries {
                if running_browsers.iter().any(|b| b == &browser_label)
                    && !active_browsers.contains(&browser_label)
                {
                    active_browsers.push(browser_label);
                }
                resolved.push(path.display().to_string());
                let (b, f, _) = scan_directory_filtered(&path, 0, None);
                total_bytes += b;
                total_files += f;
            }
            if !active_browsers.is_empty() {
                extra_note = Some(format!("Running (will be skipped): {}", active_browsers.join(", ")));
            }
        }
        Some("heavy_apps") => {
            let mut active_heavy = Vec::new();
            for (label, p) in heavy_app_cache_paths() {
                if running_heavy_apps.iter().any(|a| a == label)
                    && !active_heavy.iter().any(|a| a == label)
                {
                    active_heavy.push(label.to_string());
                }
                resolved.push(p.display().to_string());
                let (b, f, _) = scan_directory_filtered(&p, 0, None);
                total_bytes += b;
                total_files += f;
            }
            if !active_heavy.is_empty() {
                extra_note = Some(format!("Running (will be skipped): {}", active_heavy.join(", ")));
            }
        }
        Some("dev_caches") => {
            for p in dedup_paths(dev_cache_paths()) {
                resolved.push(p.display().to_string());
                let (b, f, _) = scan_directory_filtered(&p, 0, None);
                total_bytes += b;
                total_files += f;
            }
        }
        Some("hiberfil_desktop") => {
            let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            let hiber = PathBuf::from(format!(r"{}\hiberfil.sys", drive.trim_end_matches(['\\', '/'])));
            resolved.push(hiber.display().to_string());
            if system.power.laptop_shield_active {
                blocked_reason = Some("laptop_shield".to_string());
            } else if let Ok(meta) = std::fs::metadata(&hiber) {
                total_bytes = meta.len();
                total_files = 1;
            }
        }
        Some("shader_cache") => {
            let mut vendors = Vec::new();
            for (label, p) in hardware_shader_paths(system) {
                resolved.push(p.display().to_string());
                if p.exists() {
                    let (b, f, _) = scan_directory_filtered(&p, 0, None);
                    total_bytes += b;
                    total_files += f;
                    if f > 0 {
                        vendors.push(label.to_string());
                    }
                }
            }
            if !vendors.is_empty() {
                extra_note = Some(vendors.join(", "));
            }
        }
        _ => {
            for p in dedup_paths(def.paths.iter().map(|r| expand_env_path(r)).collect()) {
                resolved.push(p.display().to_string());
                let (b, f, _) = scan_directory_filtered(&p, def.min_age_hours, None);
                total_bytes += b;
                total_files += f;
            }
        }
    }

    CleanupTargetScan {
        id: def.id.clone(),
        category: def.category.clone(),
        level: def.level,
        risk_level: def.risk_level.clone(),
        default_selected: def.default_selected,
        requires_admin: def.requires_admin,
        requires_service_stop: def.requires_service_stop.clone(),
        special_kind: def.special_kind.clone(),
        i18n: def.i18n.clone(),
        bytes: total_bytes,
        file_count: total_files,
        resolved_paths: resolved,
        blocked_reason,
        extra_note,
        running_browsers: active_browsers,
    }
}

pub fn scan_cleanup_targets(system: &SystemProfile) -> Result<CleanupScanResult, String> {
    let manifest = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    let running_browsers = detect_running_browsers();
    let running_heavy_apps = detect_running_heavy_apps();
    let reboot_pending = is_windows_update_reboot_pending();

    let targets: Vec<CleanupTargetScan> = std::thread::scope(|s| {
        let handles: Vec<_> = manifest
            .targets
            .iter()
            .map(|def| {
                s.spawn(|| {
                    scan_single_target(
                        def,
                        system,
                        &running_browsers,
                        &running_heavy_apps,
                        reboot_pending,
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .map_err(|_| "Cleanup scanner worker thread panicked".to_string())
            })
            .collect::<Result<Vec<_>, String>>()
    })?;

    let total_level1_bytes = targets.iter().filter(|t| t.level == 1).map(|t| t.bytes).sum();
    let total_level2_bytes = targets.iter().filter(|t| t.level == 2).map(|t| t.bytes).sum();
    let total_level3_bytes = targets.iter().filter(|t| t.level == 3).map(|t| t.bytes).sum();

    Ok(CleanupScanResult {
        targets,
        total_level1_bytes,
        total_level2_bytes,
        total_level3_bytes,
        running_browsers,
        reboot_pending,
        scanned_at: Utc::now().to_rfc3339(),
    })
}

fn accumulate_stats(dst: &mut CleanDirStats, src: &CleanDirStats) {
    dst.bytes_freed = dst.bytes_freed.saturating_add(src.bytes_freed);
    dst.files_deleted += src.files_deleted;
    dst.skipped_locked += src.skipped_locked;
    dst.skipped_recent += src.skipped_recent;
    dst.skipped_reparse += src.skipped_reparse;
    dst.scheduled_reboot += src.scheduled_reboot;
    dst.errors += src.errors;
}

pub fn execute_cleanup(
    target_ids: &[String],
    options: CleanupExecutionOptions,
    system: &SystemProfile,
    service_backend: &dyn ServiceControlBackend,
) -> Result<CleanupExecutionReport, String> {
    execute_cleanup_with_progress(target_ids, options, system, service_backend, |_| {})
}

pub fn execute_cleanup_with_progress<F>(
    target_ids: &[String],
    options: CleanupExecutionOptions,
    system: &SystemProfile,
    service_backend: &dyn ServiceControlBackend,
    mut on_progress: F,
) -> Result<CleanupExecutionReport, String>
where
    F: FnMut(CleanupProgress),
{
    let manifest = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    let running_browsers = detect_running_browsers();
    let running_heavy_apps = detect_running_heavy_apps();
    let reboot_pending = is_windows_update_reboot_pending();
    let mut steps = Vec::new();
    let total = target_ids.len();

    for (idx, id) in target_ids.iter().enumerate() {
        let index = idx + 1;
        on_progress(CleanupProgress {
            index,
            total,
            target_id: id.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Cleaning {} ({}/{})", id, index, total),
            dry_run: options.dry_run,
        });

        let Some(def) = manifest.targets.iter().find(|t| &t.id == id) else {
            let detail = format!("Unknown cleanup target '{}'", id);
            steps.push(CleanupExecutionStep {
                target_id: id.clone(),
                dry_run: options.dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: detail.clone(),
            });
            on_progress(CleanupProgress {
                index,
                total,
                target_id: id.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run: options.dry_run,
            });
            continue;
        };

        let prefix = if options.dry_run { "[DRY-RUN] " } else { "" };

        let step = if def.special_kind.as_deref() == Some("hiberfil_desktop") {
            if system.power.laptop_shield_active {
                CleanupExecutionStep {
                    target_id: id.clone(),
                    dry_run: options.dry_run,
                    success: false,
                    bytes_freed: 0,
                    files_deleted: 0,
                    skipped_locked: 0,
                    skipped_recent: 0,
                    scheduled_reboot: 0,
                    detail: "Blocked by Laptop Shield (hibernation is preserved on laptops)".into(),
                }
            } else {
                let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
                let hiber_path = PathBuf::from(format!(
                    r"{}\hiberfil.sys",
                    drive.trim_end_matches(['\\', '/'])
                ));
                let hiber_size = std::fs::metadata(&hiber_path).map(|m| m.len()).unwrap_or(0);
                if options.dry_run {
                    CleanupExecutionStep {
                        target_id: id.clone(),
                        dry_run: true,
                        success: true,
                        bytes_freed: hiber_size,
                        files_deleted: usize::from(hiber_size > 0),
                        skipped_locked: 0,
                        skipped_recent: 0,
                        scheduled_reboot: 0,
                        detail: "[DRY-RUN] powercfg -h off".into(),
                    }
                } else {
                    match Command::new("powercfg.exe")
                        .args(["-h", "off"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .output()
                    {
                        Ok(out) => CleanupExecutionStep {
                            target_id: id.clone(),
                            dry_run: false,
                            success: out.status.success(),
                            bytes_freed: if out.status.success() { hiber_size } else { 0 },
                            files_deleted: usize::from(out.status.success() && hiber_size > 0),
                            skipped_locked: 0,
                            skipped_recent: 0,
                            scheduled_reboot: 0,
                            detail: if out.status.success() {
                                "Executed powercfg -h off".into()
                            } else {
                                String::from_utf8_lossy(&out.stderr).trim().to_string()
                            },
                        },
                        Err(e) => CleanupExecutionStep {
                            target_id: id.clone(),
                            dry_run: false,
                            success: false,
                            bytes_freed: 0,
                            files_deleted: 0,
                            skipped_locked: 0,
                            skipped_recent: 0,
                            scheduled_reboot: 0,
                            detail: format!("Failed to launch powercfg.exe: {}", e),
                        },
                    }
                }
            }
        } else if def.special_kind.as_deref() == Some("win_update_cache") && reboot_pending {
            CleanupExecutionStep {
                target_id: id.clone(),
                dry_run: options.dry_run,
                success: false,
                bytes_freed: 0,
                files_deleted: 0,
                skipped_locked: 0,
                skipped_recent: 0,
                scheduled_reboot: 0,
                detail: "Skipped: Windows Update has a pending reboot (RebootRequired exists)".into(),
            }
        } else if def.special_kind.as_deref() == Some("recycle_bin") {
            match empty_recycle_bin(options.dry_run) {
                Ok((bytes, items)) => CleanupExecutionStep {
                    target_id: id.clone(),
                    dry_run: options.dry_run,
                    success: true,
                    bytes_freed: bytes,
                    files_deleted: items as usize,
                    skipped_locked: 0,
                    skipped_recent: 0,
                    scheduled_reboot: 0,
                    detail: format!("{}Recycle Bin ({} items)", prefix, items),
                },
                Err(e) => CleanupExecutionStep {
                    target_id: id.clone(),
                    dry_run: options.dry_run,
                    success: false,
                    bytes_freed: 0,
                    files_deleted: 0,
                    skipped_locked: 0,
                    skipped_recent: 0,
                    scheduled_reboot: 0,
                    detail: e,
                },
            }
        } else {
            // Acquire RAII ServiceRestoreGuard if required
            match ServiceRestoreGuard::acquire(
                service_backend,
                &def.requires_service_stop,
                options.dry_run,
            ) {
                Err(e) => CleanupExecutionStep {
                    target_id: id.clone(),
                    dry_run: options.dry_run,
                    success: false,
                    bytes_freed: 0,
                    files_deleted: 0,
                    skipped_locked: 0,
                    skipped_recent: 0,
                    scheduled_reboot: 0,
                    detail: e,
                },
                Ok(_svc_guard) => {
                    let mut agg = CleanDirStats::default();
                    let mut skipped_running = Vec::new();
                    let mut record_clean = |res: Result<CleanDirStats, crate::guardrails::ProtectedPathError>| match res {
                        Ok(st) => accumulate_stats(&mut agg, &st),
                        Err(e) => {
                            agg.errors += 1;
                            tracing::warn!("ProtectedPath blocked during cleanup '{}': {}", id, e);
                        }
                    };
                    match def.special_kind.as_deref() {
                        Some("thumbnail_cache") => {
                            for p in dedup_paths(def.paths.iter().map(|r| expand_env_path(r)).collect()) {
                                record_clean(clean_directory_contents(
                                    &p,
                                    def.min_age_hours,
                                    Some(&thumbnail_filter),
                                    options.dry_run,
                                    options.schedule_locked_on_reboot,
                                ));
                            }
                        }
                        Some("browsers_multi") => {
                            for (browser_label, p) in browser_cache_paths() {
                                if running_browsers.iter().any(|b| b == &browser_label) {
                                    if !skipped_running.contains(&browser_label) {
                                        skipped_running.push(browser_label);
                                    }
                                    continue;
                                }
                                record_clean(clean_directory_contents(
                                    &p,
                                    0,
                                    None,
                                    options.dry_run,
                                    options.schedule_locked_on_reboot,
                                ));
                            }
                        }
                        Some("heavy_apps") => {
                            for (app_label, p) in heavy_app_cache_paths() {
                                if running_heavy_apps.iter().any(|a| a == app_label) {
                                    if !skipped_running.iter().any(|s| s == app_label) {
                                        skipped_running.push(app_label.to_string());
                                    }
                                    continue;
                                }
                                record_clean(clean_directory_contents(
                                    &p,
                                    0,
                                    None,
                                    options.dry_run,
                                    options.schedule_locked_on_reboot,
                                ));
                            }
                        }
                        Some("dev_caches") => {
                            for p in dedup_paths(dev_cache_paths()) {
                                record_clean(clean_directory_contents(
                                    &p,
                                    0,
                                    None,
                                    options.dry_run,
                                    options.schedule_locked_on_reboot,
                                ));
                            }
                        }
                        Some("shader_cache") => {
                            for (_, p) in hardware_shader_paths(system) {
                                record_clean(clean_directory_contents(
                                    &p,
                                    0,
                                    None,
                                    options.dry_run,
                                    options.schedule_locked_on_reboot,
                                ));
                            }
                        }
                        _ => {
                            for p in dedup_paths(def.paths.iter().map(|r| expand_env_path(r)).collect()) {
                                record_clean(clean_directory_contents(
                                    &p,
                                    def.min_age_hours,
                                    None,
                                    options.dry_run,
                                    options.schedule_locked_on_reboot,
                                ));
                            }
                        }
                    }

                    let skip_label = if def.special_kind.as_deref() == Some("heavy_apps") {
                        "Running heavy apps skipped"
                    } else {
                        "Running browsers skipped"
                    };
                    let extra_skip = if skipped_running.is_empty() {
                        String::new()
                    } else {
                        format!(" | {}: {}", skip_label, skipped_running.join(", "))
                    };
                    let step_ok = agg.errors == 0;
                    let step_detail = format!(
                        "{}{} files ({:.2} MB), {} locked, {} recent, {} reboot-queued{}",
                        prefix,
                        agg.files_deleted,
                        agg.bytes_freed as f64 / (1024.0 * 1024.0),
                        agg.skipped_locked,
                        agg.skipped_recent,
                        agg.scheduled_reboot,
                        extra_skip
                    );
                    CleanupExecutionStep {
                        target_id: id.clone(),
                        dry_run: options.dry_run,
                        success: step_ok,
                        bytes_freed: agg.bytes_freed,
                        files_deleted: agg.files_deleted,
                        skipped_locked: agg.skipped_locked,
                        skipped_recent: agg.skipped_recent,
                        scheduled_reboot: agg.scheduled_reboot,
                        detail: step_detail,
                    }
                }
            }
        };

        let done_ok = step.success;
        let done_detail = step.detail.clone();
        steps.push(step);
        on_progress(CleanupProgress {
            index,
            total,
            target_id: id.clone(),
            phase: "done".into(),
            success: Some(done_ok),
            detail: done_detail,
            dry_run: options.dry_run,
        });
    }

    let total_bytes_freed = steps.iter().map(|s| s.bytes_freed).sum();
    let total_files_deleted = steps.iter().map(|s| s.files_deleted).sum();
    let total_skipped_locked = steps.iter().map(|s| s.skipped_locked).sum();
    let total_scheduled_reboot = steps.iter().map(|s| s.scheduled_reboot).sum();

    Ok(CleanupExecutionReport {
        dry_run: options.dry_run,
        total_bytes_freed,
        total_files_deleted,
        total_skipped_locked,
        total_scheduled_reboot,
        executed_at: Utc::now().to_rfc3339(),
        steps,
    })
}
