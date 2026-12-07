#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
struct OwnedWinHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for OwnedWinHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Handle was returned by a Win32 creation/open call and is owned exclusively by this wrapper.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, Error)]
pub enum PackageHubError {
    #[error("Failed to parse apps.json: {0}")]
    Parse(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageManagerKind {
    Winget,
    Choco,
    Scoop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageActionKind {
    Install,
    Upgrade,
    Uninstall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub foss: bool,
    #[serde(default)]
    pub optimized: bool,
    #[serde(default)]
    pub replaces: Option<String>,
    #[serde(default)]
    pub ram_estimate: Option<String>,
    #[serde(default)]
    pub footprint: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub winget_id: Option<String>,
    pub choco_id: Option<String>,
    pub scoop_id: Option<String>,
    pub description_es: String,
    pub description_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPackTiers {
    pub lite: Vec<String>,
    pub base: Vec<String>,
    pub full: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPack {
    pub id: String,
    pub name_es: String,
    pub name_en: String,
    pub description_es: String,
    pub description_en: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub badge_es: Option<String>,
    #[serde(default)]
    pub badge_en: Option<String>,
    #[serde(default)]
    pub tiers: Option<AppPackTiers>,
    pub app_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppsManifest {
    pub version: String,
    pub packs: Vec<AppPack>,
    pub apps: Vec<AppEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManagersStatus {
    pub winget: bool,
    pub choco: bool,
    pub scoop: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppHubCatalog {
    pub managers: PackageManagersStatus,
    pub packs: Vec<AppPack>,
    pub apps: Vec<AppEntry>,
    pub installed_app_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageStepLog {
    pub app_id: String,
    pub command_line: String,
    pub success: bool,
    pub dry_run: bool,
    pub output: String,
    #[serde(default)]
    pub reboot_required: bool,
    #[serde(default)]
    pub self_updater_noop: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageExecutionResult {
    pub dry_run: bool,
    pub succeeded: usize,
    pub skipped_or_failed: usize,
    pub logs: Vec<PackageStepLog>,
    #[serde(default)]
    pub reboot_required: bool,
    #[serde(default)]
    pub reboot_packages: Vec<String>,
    #[serde(default)]
    pub reboot_intercepted: bool,
    #[serde(default)]
    pub remaining_upgrades: Option<Vec<OutdatedPackageEntry>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageProgressUpdate {
    pub index: usize,
    pub total: usize,
    pub app_id: String,
    pub app_name: String,
    pub phase: String,
    pub success: Option<bool>,
    pub detail: String,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutdatedPackageEntry {
    pub name: String,
    pub winget_id: String,
    pub installed_version: String,
    pub available_version: String,
    pub catalog_app_id: Option<String>,
}

pub const EMBEDDED_APPS_JSON: &str = include_str!("../../../manifests/apps.json");

pub fn load_embedded_apps_manifest() -> Result<AppsManifest, PackageHubError> {
    Ok(serde_json::from_str(EMBEDDED_APPS_JSON)?)
}

fn command_exists(bin: &str) -> bool {
    Command::new("where.exe")
        .arg(bin)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn detect_managers() -> PackageManagersStatus {
    PackageManagersStatus {
        winget: command_exists("winget"),
        choco: command_exists("choco"),
        scoop: command_exists("scoop"),
    }
}

fn resolve_windows_binary(prog: &str) -> String {
    if !matches!(prog, "scoop" | "choco") {
        return prog.to_string();
    }
    if let Ok(out) = Command::new("where.exe")
        .arg(prog)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let lines: Vec<String> = text
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            if let Some(exe) = lines
                .iter()
                .find(|l| l.to_ascii_lowercase().ends_with(".exe"))
            {
                return exe.clone();
            }
            if let Some(shim) = lines.iter().find(|l| {
                let low = l.to_ascii_lowercase();
                low.ends_with(".cmd") || low.ends_with(".bat")
            }) {
                return shim.clone();
            }
            if let Some(first) = lines.into_iter().next() {
                return first;
            }
        }
    }
    prog.to_string()
}

fn run_command_with_timeout(
    prog: &str,
    args: &[String],
    timeout: Duration,
) -> Result<(Option<i32>, String), String> {
    let resolved = resolve_windows_binary(prog);
    let mut cmd = if resolved.to_ascii_lowercase().ends_with(".cmd")
        || resolved.to_ascii_lowercase().ends_with(".bat")
    {
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(&resolved).args(args);
        c
    } else {
        let mut c = Command::new(&resolved);
        c.args(args);
        c
    };

    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", resolved, e))?;

    #[cfg(windows)]
    let job_guard = {
        use std::os::windows::io::AsRawHandle;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};

        // SAFETY: Creating an anonymous Job Object (not kill-on-close) and assigning the child process so timed-out trees can be terminated.
        unsafe {
            CreateJobObjectW(None, PCWSTR::null()).ok().and_then(|job| {
                let guard = OwnedWinHandle(job);
                if AssignProcessToJobObject(guard.0, HANDLE(child.as_raw_handle())).is_ok() {
                    Some(guard)
                } else {
                    None
                }
            })
        }
    };

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let start = Instant::now();
    let last_activity_secs = Arc::new(AtomicU64::new(0));

    let out_act = Arc::clone(&last_activity_secs);
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        if let Some(mut p) = stdout_pipe {
            while let Ok(n) = p.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                out_act.store(start.elapsed().as_secs(), Ordering::Relaxed);
            }
        }
        buf
    });
    let err_act = Arc::clone(&last_activity_secs);
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        if let Some(mut p) = stderr_pipe {
            while let Ok(n) = p.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                err_act.store(start.elapsed().as_secs(), Ordering::Relaxed);
            }
        }
        buf
    });

    let idle_limit_secs = timeout.as_secs().max(1);
    let hard_cap_secs = timeout.as_secs().saturating_mul(3).max(900);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                let elapsed_secs = start.elapsed().as_secs();
                let idle_secs = elapsed_secs.saturating_sub(last_activity_secs.load(Ordering::Relaxed));
                if idle_secs >= idle_limit_secs || elapsed_secs >= hard_cap_secs {
                    timed_out = true;
                    #[cfg(windows)]
                    if let Some(ref job) = job_guard {
                        // SAFETY: Terminates the stuck child and any spawned installer/extractor descendants holding temp/DB locks.
                        let _ = unsafe {
                            windows::Win32::System::JobObjects::TerminateJobObject(job.0, 1)
                        };
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = out_handle.join();
                let _ = err_handle.join();
                return Err(format!("Failed waiting on '{}': {}", resolved, e));
            }
        }
    };

    #[cfg(windows)]
    if !timed_out {
        if let Some(ref job) = job_guard {
            use windows::Win32::System::JobObjects::{
                JobObjectBasicAccountingInformation, QueryInformationJobObject,
                JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            };
            let wait_deadline = Instant::now() + Duration::from_secs(6);
            while Instant::now() < wait_deadline {
                let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
                // SAFETY: Valid Job Object handle and properly sized output struct.
                let ok = unsafe {
                    QueryInformationJobObject(
                        Some(job.0),
                        JobObjectBasicAccountingInformation,
                        &mut info as *mut _ as *mut core::ffi::c_void,
                        std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                        None,
                    )
                    .is_ok()
                };
                if !ok || info.ActiveProcesses == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            wait_for_msi_idle(Duration::from_secs(45));
        }
    }

    let out_bytes = out_handle.join().unwrap_or_default();
    let err_bytes = err_handle.join().unwrap_or_default();
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_bytes),
        String::from_utf8_lossy(&err_bytes)
    );

    if timed_out {
        return Err(format!(
            "Timed out after {}s idle ({}s total) waiting for '{}' — {}",
            idle_limit_secs,
            start.elapsed().as_secs(),
            prog,
            format_tail_snippet(&combined, 240)
        ));
    }

    Ok((status.and_then(|s| s.code()), combined))
}

fn format_tail_snippet(raw: &str, max_chars: usize) -> String {
    let cleaned_lines: Vec<&str> = raw
        .lines()
        .filter_map(|line| {
            let after_cr = line.rsplit('\r').next().unwrap_or("").trim();
            if after_cr.is_empty() || after_cr.chars().all(|c| matches!(c, '-' | '\\' | '|' | '/' | '█' | '▒' | ' ')) {
                None
            } else {
                Some(after_cr)
            }
        })
        .collect();
    let joined = cleaned_lines.join(" | ");
    let total_chars = joined.chars().count();
    if total_chars <= max_chars {
        joined
    } else {
        joined.chars().skip(total_chars - max_chars).collect()
    }
}

/// Parses `winget export` JSON and returns exact matching app IDs from the manifest.
pub fn match_winget_export_json(raw_json: &str, manifest: &AppsManifest) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) else {
        return Vec::new();
    };
    let mut installed_ids: HashSet<String> = HashSet::new();
    if let Some(sources) = val.get("Sources").and_then(|s| s.as_array()) {
        for src in sources {
            if let Some(pkgs) = src.get("Packages").and_then(|p| p.as_array()) {
                for pkg in pkgs {
                    if let Some(id) = pkg.get("PackageIdentifier").and_then(|v| v.as_str()) {
                        let low = id.trim().to_ascii_lowercase();
                        if !low.is_empty() {
                            installed_ids.insert(low);
                        }
                    }
                }
            }
        }
    }

    manifest
        .apps
        .iter()
        .filter(|app| {
            app.winget_id
                .as_ref()
                .is_some_and(|wid| installed_ids.contains(&wid.to_ascii_lowercase()))
        })
        .map(|app| app.id.clone())
        .collect()
}

/// Matches exact whitespace-delimited WinGet package IDs to avoid substring false positives
/// (e.g. `Mozilla.Firefox.ESR` must not match `Mozilla.Firefox`), plus unambiguous `…`-truncated IDs >= 20 chars.
pub fn match_winget_list_output(stdout: &str, manifest: &AppsManifest) -> Vec<String> {
    let mut exact_tokens: HashSet<String> = HashSet::new();
    let mut truncated_prefixes: Vec<String> = Vec::new();

    for tok in stdout.split_whitespace() {
        let low = tok.to_ascii_lowercase();
        if let Some(pref) = low.strip_suffix('…') {
            if pref.chars().count() >= 20 {
                truncated_prefixes.push(pref.to_string());
            }
        } else {
            exact_tokens.insert(low);
        }
    }

    let all_winget_ids: Vec<String> = manifest
        .apps
        .iter()
        .filter_map(|a| a.winget_id.as_ref().map(|w| w.to_ascii_lowercase()))
        .collect();

    manifest
        .apps
        .iter()
        .filter(|app| {
            let Some(wid) = app.winget_id.as_ref() else {
                return false;
            };
            let w_low = wid.to_ascii_lowercase();
            if exact_tokens.contains(&w_low) {
                return true;
            }
            truncated_prefixes.iter().any(|pref| {
                w_low.starts_with(pref)
                    && all_winget_ids.iter().filter(|other| other.starts_with(pref)).count() == 1
            })
        })
        .map(|app| app.id.clone())
        .collect()
}

pub fn detect_installed_winget_ids(manifest: &AppsManifest) -> Vec<String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let export_path = std::env::temp_dir().join(format!(
        "winutility_db_winget_export_{}_{}.json",
        std::process::id(),
        nanos
    ));
    let export_str = export_path.display().to_string();
    let export_args = vec![
        "export".to_string(),
        "-o".to_string(),
        export_str,
        "--source".to_string(),
        "winget".to_string(),
        "--accept-source-agreements".to_string(),
        "--disable-interactivity".to_string(),
    ];

    let export_res = run_command_with_timeout("winget", &export_args, Duration::from_secs(45));
    let exported_raw = std::fs::read_to_string(&export_path).ok();
    let _ = std::fs::remove_file(&export_path);

    if let (Ok((Some(0), _)), Some(raw)) = (export_res, exported_raw) {
        let matched = match_winget_export_json(&raw, manifest);
        if !matched.is_empty() {
            return matched;
        }
    }

    let list_args = vec![
        "list".to_string(),
        "--source".to_string(),
        "winget".to_string(),
        "--accept-source-agreements".to_string(),
        "--disable-interactivity".to_string(),
    ];
    match run_command_with_timeout("winget", &list_args, Duration::from_secs(45)) {
        Ok((Some(0), text)) => match_winget_list_output(&text, manifest),
        _ => Vec::new(),
    }
}

pub fn build_package_command(
    app: &AppEntry,
    manager: PackageManagerKind,
    action: PackageActionKind,
) -> Option<(String, Vec<String>)> {
    match manager {
        PackageManagerKind::Winget => {
            let pkg = app.winget_id.as_ref()?.clone();
            let args = match action {
                PackageActionKind::Install => vec![
                    "install".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--source".into(),
                    "winget".into(),
                    "--silent".into(),
                    "--disable-interactivity".into(),
                    "--accept-package-agreements".into(),
                    "--accept-source-agreements".into(),
                ],
                PackageActionKind::Upgrade => vec![
                    "upgrade".into(),
                    "--id".into(),
                    pkg,
                    "-e".into(),
                    "--source".into(),
                    "winget".into(),
                    "--silent".into(),
                    "--disable-interactivity".into(),
                    "--accept-package-agreements".into(),
                    "--accept-source-agreements".into(),
                ],
                PackageActionKind::Uninstall => vec![
                    "uninstall".into(),
                    pkg,
                    "-e".into(),
                    "--silent".into(),
                    "--disable-interactivity".into(),
                    "--accept-source-agreements".into(),
                ],
            };
            Some(("winget".into(), args))
        }
        PackageManagerKind::Choco => {
            let pkg = app.choco_id.as_ref()?.clone();
            let sub = match action {
                PackageActionKind::Install => "install",
                PackageActionKind::Upgrade => "upgrade",
                PackageActionKind::Uninstall => "uninstall",
            };
            Some(("choco".into(), vec![sub.into(), pkg, "-y".into()]))
        }
        PackageManagerKind::Scoop => {
            let pkg = app.scoop_id.as_ref()?.clone();
            let sub = match action {
                PackageActionKind::Install => "install",
                PackageActionKind::Upgrade => "update",
                PackageActionKind::Uninstall => "uninstall",
            };
            Some(("scoop".into(), vec![sub.into(), pkg]))
        }
    }
}

#[cfg(windows)]
pub fn wait_for_msi_idle(max_wait: Duration) {
    use windows::core::w;
    use windows::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        OpenMutexW, ReleaseMutex, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
    };

    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        // SAFETY: Static null-terminated UTF-16 mutex name; handle closed via OwnedWinHandle.
        let res = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Global\\_MSIExecute")) };
        let Ok(raw_handle) = res else {
            return;
        };
        let guard = OwnedWinHandle(raw_handle);
        // SAFETY: Valid mutex handle just returned by OpenMutexW; zero-timeout poll checks whether MSI actually owns it.
        let wait = unsafe { WaitForSingleObject(guard.0, 0) };
        if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
            // SAFETY: Current thread acquired ownership of the unowned mutex; release it immediately.
            let _ = unsafe { ReleaseMutex(guard.0) };
            return;
        }
        if wait != WAIT_TIMEOUT {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(not(windows))]
pub fn wait_for_msi_idle(_max_wait: Duration) {}

pub fn wait_for_other_winget_idle(max_wait: Duration) {
    use sysinfo::{ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else {
        return;
    };
    let my_pid = std::process::id();
    let deadline = Instant::now() + max_wait;
    loop {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let busy = sys.processes().iter().any(|(pid, proc_info)| {
            if pid.as_u32() == my_pid {
                return false;
            }
            let name = proc_info.name().to_string_lossy().to_ascii_lowercase();
            name == "winget.exe" || name == "winget"
        });
        if !busy || Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}

#[cfg(windows)]
pub fn abort_pending_system_shutdown() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Shutdown::AbortSystemShutdownW;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    // SAFETY: Best-effort enables SeShutdownPrivilege on the current process token before calling AbortSystemShutdownW(NULL).
    unsafe {
        let mut raw_token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut raw_token,
        )
        .is_ok()
        {
            let token = OwnedWinHandle(raw_token);
            let mut luid = LUID::default();
            if LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid).is_ok() {
                let mut tp = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    ..Default::default()
                };
                tp.Privileges[0].Luid = luid;
                tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
                let _ = AdjustTokenPrivileges(token.0, false, Some(&tp), 0, None, None);
            }
        }
        AbortSystemShutdownW(PCWSTR::null()).is_ok()
    }
}

#[cfg(not(windows))]
pub fn abort_pending_system_shutdown() -> bool {
    false
}

struct ShutdownAbortWatchdog {
    stop: Arc<AtomicBool>,
    intercepted: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ShutdownAbortWatchdog {
    fn start(active: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let intercepted = Arc::new(AtomicBool::new(false));
        let handle = if active {
            let s = Arc::clone(&stop);
            let i = Arc::clone(&intercepted);
            Some(std::thread::spawn(move || {
                while !s.load(Ordering::Relaxed) {
                    if abort_pending_system_shutdown() {
                        i.store(true, Ordering::SeqCst);
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            }))
        } else {
            None
        };
        Self {
            stop,
            intercepted,
            handle,
        }
    }

    fn stop_and_check(&mut self) -> bool {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        self.intercepted.load(Ordering::SeqCst)
    }
}

impl Drop for ShutdownAbortWatchdog {
    fn drop(&mut self) {
        let _ = self.stop_and_check();
    }
}

#[cfg(windows)]
pub fn probe_windows_reboot_markers() -> bool {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending")
        .is_ok()
        || hklm
            .open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired")
            .is_ok()
}

#[cfg(not(windows))]
pub fn probe_windows_reboot_markers() -> bool {
    false
}

pub fn is_reboot_exit_code(manager: PackageManagerKind, code: Option<i32>) -> bool {
    const WINGET_REBOOT_REQUIRED: i32 = 0x8A15_0109u32 as i32;
    const WINGET_REBOOT_INITIATED: i32 = 0x8A15_010Au32 as i32;

    match manager {
        PackageManagerKind::Winget => matches!(
            code,
            Some(3010 | 1641 | WINGET_REBOOT_REQUIRED | WINGET_REBOOT_INITIATED)
        ),
        PackageManagerKind::Choco => matches!(code, Some(3010 | 1641)),
        PackageManagerKind::Scoop => false,
    }
}

pub fn request_system_restart(dry_run: bool) -> Result<String, String> {
    if dry_run {
        return Ok("[DRY-RUN] shutdown.exe /r /t 5".to_string());
    }
    let status = Command::new("shutdown.exe")
        .args([
            "/r",
            "/t",
            "5",
            "/c",
            "WinUtility DB: Reinicio confirmado por el usuario para completar actualizaciones.",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Failed to invoke shutdown.exe: {}", e))?;
    if status.success() {
        Ok("Windows restart scheduled in 5 seconds.".to_string())
    } else {
        Err(format!(
            "shutdown.exe exited with status {:?}",
            status.code()
        ))
    }
}

fn is_portable_uninstall_error(code: Option<i32>, combined_output: &str) -> bool {
    const PORTABLE_UNINSTALL_FAILED: i32 = 0x8A15_0057u32 as i32;
    if code == Some(PORTABLE_UNINSTALL_FAILED) {
        return true;
    }
    let low = combined_output.to_lowercase();
    low.contains("no se puede quitar el paquete port")
        || low.contains("failed to uninstall portable package")
}

pub fn classify_winget_exit(
    code: Option<i32>,
    action: PackageActionKind,
    combined_output: &str,
) -> (bool, bool, Option<&'static str>) {
    const UPDATE_NOT_APPLICABLE: i32 = 0x8A15_002Bu32 as i32; // -1978335189
    const PACKAGE_ALREADY_INSTALLED: i32 = 0x8A15_010Du32 as i32; // -1978334963
    const INSTALL_DOWNGRADE: i32 = 0x8A15_010Eu32 as i32; // newer version already installed
    const NO_APPLICATIONS_FOUND: i32 = 0x8A15_0014u32 as i32;
    const REBOOT_REQUIRED: i32 = 3010;
    const REBOOT_INITIATED: i32 = 1641;
    const WINGET_REBOOT_REQUIRED: i32 = 0x8A15_0109u32 as i32;
    const WINGET_REBOOT_INITIATED: i32 = 0x8A15_010Au32 as i32;
    const WINGET_INSTALL_IN_PROGRESS: i32 = 0x8A15_0102u32 as i32;
    const WINGET_ADMIN_REQUIRED: i32 = 0x8A15_0101u32 as i32;
    const WINGET_FILE_IN_USE: i32 = 0x8A15_0103u32 as i32;
    const WINGET_REBOOT_REQUIRED_TO_INSTALL: i32 = 0x8A15_0108u32 as i32;
    const INSTALLER_HASH_MISMATCH: i32 = 0x8A15_0011u32 as i32;
    const COMMAND_FAILED: i32 = 0x8A15_0003u32 as i32;
    const PORTABLE_SYMLINK_IS_DIR: i32 = 0x8A15_0055u32 as i32;
    const PROHIBITS_ELEVATION: i32 = 0x8A15_0056u32 as i32;
    const SHARING_VIOLATION_HR: i32 = 0x8007_0020u32 as i32;
    const MSI_INSTALL_IN_PROGRESS: i32 = 1618;
    const MSI_INSTALL_IN_PROGRESS_HR: i32 = 0x8007_0652u32 as i32;
    const WINET_CANNOT_CONNECT: i32 = 0x8007_2EFDu32 as i32;
    const WINET_TIMEOUT: i32 = 0x8007_2EE2u32 as i32;
    const WINET_NAME_NOT_RESOLVED: i32 = 0x8007_2EE7u32 as i32;
    const HTTP_NOT_FOUND_404: i32 = 0x8019_0194u32 as i32;

    if code == Some(0) {
        return (true, false, None);
    }

    if matches!(
        code,
        Some(
            REBOOT_REQUIRED
                | REBOOT_INITIATED
                | WINGET_REBOOT_REQUIRED
                | WINGET_REBOOT_INITIATED
        )
    ) {
        return (true, false, Some("Installed (reboot required to finish)"));
    }

    if matches!(
        action,
        PackageActionKind::Install | PackageActionKind::Upgrade
    ) && matches!(
        code,
        Some(UPDATE_NOT_APPLICABLE | PACKAGE_ALREADY_INSTALLED | INSTALL_DOWNGRADE)
    ) {
        return (true, false, Some("Already installed / up to date"));
    }

    if action == PackageActionKind::Uninstall && code == Some(NO_APPLICATIONS_FOUND) {
        return (true, false, Some("Already uninstalled"));
    }

    if code == Some(INSTALLER_HASH_MISMATCH) {
        return (false, false, Some("Installer hash mismatch in WinGet manifest"));
    }

    if code == Some(PORTABLE_SYMLINK_IS_DIR) {
        return (false, false, Some("Portable symlink conflict in WinGet\\Links"));
    }

    if code == Some(PROHIBITS_ELEVATION) {
        return (false, false, Some("Installer prohibits running elevated as Administrator"));
    }

    if code == Some(WINGET_ADMIN_REQUIRED) {
        return (false, false, Some("Installer requires Administrator privileges"));
    }

    if code == Some(WINGET_REBOOT_REQUIRED_TO_INSTALL) {
        return (false, false, Some("Pending Windows reboot is blocking this installer"));
    }

    if code == Some(WINGET_FILE_IN_USE) {
        return (false, true, Some("Application files are in use — close the app and retry"));
    }

    if is_portable_uninstall_error(code, combined_output) {
        return (
            false,
            true,
            Some("Portable package uninstall failed (locked, elevated scope mismatch, or stale entry)"),
        );
    }

    let low = combined_output.to_lowercase();
    let is_file_locked = code == Some(SHARING_VIOLATION_HR)
        || (code == Some(COMMAND_FAILED)
            && (low.contains("access is denied")
                || low.contains("acceso denegado")
                || low.contains("being used by another process")
                || low.contains("utilizado por otro proceso")));
    if is_file_locked {
        return (false, true, Some("File temporarily locked by Defender or running app"));
    }
    if code == Some(WINGET_INSTALL_IN_PROGRESS) {
        return (
            false,
            true,
            Some("Another installation is already in progress (MSI 1618)"),
        );
    }
    let is_msi_busy = matches!(
        code,
        Some(MSI_INSTALL_IN_PROGRESS | MSI_INSTALL_IN_PROGRESS_HR)
    ) || low.contains("1618")
        || low.contains("another installation is already in progress")
        || low.contains("ya hay otra instalación")
        || low.contains("ya hay otra instalacion");

    let is_transient_network = matches!(
        code,
        Some(WINET_CANNOT_CONNECT | WINET_TIMEOUT | WINET_NAME_NOT_RESOLVED | HTTP_NOT_FOUND_404)
    ) || low.contains("0x8019")
        || low.contains("0x80072e")
        || low.contains("timed out")
        || low.contains("failed to download")
        || low.contains("network error")
        || low.contains("connection reset");

    if is_msi_busy || is_transient_network {
        return (false, true, Some("Transient MSI/download error"));
    }

    (false, false, None)
}

pub fn classify_choco_exit(
    code: Option<i32>,
    combined_output: &str,
) -> (bool, bool, Option<&'static str>) {
    match code {
        Some(0) => (true, false, None),
        Some(3010 | 1641) => (true, false, Some("Installed (reboot required to finish)")),
        Some(1618) => (false, true, Some("Transient MSI/download error")),
        _ => {
            let low = combined_output.to_ascii_lowercase();
            if low.contains("1618")
                || low.contains("another installation is already in progress")
                || low.contains("timed out")
            {
                (false, true, Some("Transient MSI/download error"))
            } else {
                (false, false, None)
            }
        }
    }
}

fn format_exit_note(code: Option<i32>, note: Option<&'static str>) -> String {
    match (code, note) {
        (Some(0), _) => String::new(),
        (Some(c), Some(n)) => format!("{} (0x{:08X})", n, c as u32),
        (Some(c), None) => format!("Exit code {} (0x{:08X})", c, c as u32),
        (None, Some(n)) => n.to_string(),
        (None, None) => "Terminated without exit code".to_string(),
    }
}

struct PackageRetryParams<'a> {
    prog: &'a str,
    args: &'a [String],
    manager: PackageManagerKind,
    action: PackageActionKind,
    uninstall_id: &'a str,
    index: usize,
    total: usize,
    app_id: &'a str,
    app_name: &'a str,
}

#[cfg(windows)]
fn read_lghub_arp_state() -> Option<(String, std::path::PathBuf)> {
    use std::path::PathBuf;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key_paths = [
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{521c89be-637f-4274-a840-baaf7460c2b2}",
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{521c89be-637f-4274-a840-baaf7460c2b2}",
    ];
    for kp in key_paths {
        if let Ok(sub) = hklm.open_subkey(kp) {
            let ver: String = sub.get_value("DisplayVersion").unwrap_or_default();
            let default_path = PathBuf::from(r"C:\Program Files\LGHUB\lghub_software_manager.exe");
            if default_path.is_file() {
                return Some((ver, default_path));
            }
            if let Ok(uninst) = sub.get_value::<String, _>("UninstallString") {
                let raw = uninst.trim();
                let exe_part = if let Some(rest) = raw.strip_prefix('"') {
                    rest.split('"').next().unwrap_or("")
                } else {
                    raw.split(" --").next().unwrap_or(raw).trim()
                };
                let p = PathBuf::from(exe_part);
                if p.is_file() {
                    return Some((ver, p));
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn is_lghub_software_manager_running() -> bool {
    use sysinfo::{ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else {
        return false;
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    sys.processes().values().any(|p| {
        let n = p.name().to_string_lossy().to_ascii_lowercase();
        n == "lghub_software_manager.exe" || n == "lghub_software_manager"
    })
}

#[cfg(windows)]
fn wait_for_lghub_manager_completion<F>(
    max_wait: Duration,
    index: usize,
    total: usize,
    app_id: &str,
    app_name: &str,
    phase_msg: &str,
    on_progress: &mut F,
) where
    F: FnMut(PackageProgressUpdate),
{
    // Give the detached %TEMP%\ghub-*\lghub_software_manager.exe process time to spawn via cmd /c start.
    std::thread::sleep(Duration::from_millis(3500));
    let start = Instant::now();
    let mut idle_ticks = 0u32;
    let mut tick = 0u32;
    while start.elapsed() < max_wait {
        if is_lghub_software_manager_running() {
            idle_ticks = 0;
        } else {
            idle_ticks += 1;
            if idle_ticks >= 2 {
                return;
            }
        }
        tick += 1;
        if tick.is_multiple_of(6) {
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: app_id.to_string(),
                app_name: app_name.to_string(),
                phase: "running".into(),
                success: None,
                detail: format!("{} ({}s)...", phase_msg, start.elapsed().as_secs()),
                dry_run: false,
            });
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_lghub_manager_stage<F>(
    sw_mgr: &std::path::Path,
    args: &[&str],
    max_wait: Duration,
    index: usize,
    total: usize,
    app_id: &str,
    app_name: &str,
    phase_msg: &str,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(PackageProgressUpdate),
{
    let mut child = Command::new(sw_mgr)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", sw_mgr.display(), e))?;

    let launcher_deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < launcher_deadline {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(250)),
            Err(_) => break,
        }
    }
    wait_for_lghub_manager_completion(
        max_wait,
        index,
        total,
        app_id,
        app_name,
        phase_msg,
        on_progress,
    );
    Ok(())
}

#[cfg(windows)]
fn upgrade_logitech_ghub_silent<F>(
    params: &PackageRetryParams<'_>,
    on_progress: &mut F,
) -> Option<(bool, String, bool)>
where
    F: FnMut(PackageProgressUpdate),
{
    let (before_ver, sw_mgr) = read_lghub_arp_state()?;

    // Stage 1: Apply pre-staged depot update in-place if C:\ProgramData\LGHUB\next.json exists.
    if std::path::Path::new(r"C:\ProgramData\LGHUB\next.json").is_file() {
        let stage1_msg = "Applying Logitech G HUB staged silent update (--silent --update)...";
        on_progress(PackageProgressUpdate {
            index: params.index,
            total: params.total,
            app_id: params.app_id.to_string(),
            app_name: params.app_name.to_string(),
            phase: "running".into(),
            success: None,
            detail: stage1_msg.into(),
            dry_run: false,
        });
        if run_lghub_manager_stage(
            &sw_mgr,
            &["--silent", "--update"],
            Duration::from_secs(210),
            params.index,
            params.total,
            params.app_id,
            params.app_name,
            stage1_msg,
            on_progress,
        )
        .is_ok()
        {
            if let Some((after_ver, _)) = read_lghub_arp_state() {
                if !after_ver.is_empty() && after_ver != before_ver {
                    return Some((
                        true,
                        format!("Logitech G HUB updated ({} -> {})", before_ver, after_ver),
                        false,
                    ));
                }
            }
        }
    }

    // Stage 2: Settings-preserving clean silent replacement (--silent --repair --save_settings + winget install --force).
    let stage2_msg = "Performing settings-preserving clean upgrade of Logitech G HUB (--save_settings)...";
    on_progress(PackageProgressUpdate {
        index: params.index,
        total: params.total,
        app_id: params.app_id.to_string(),
        app_name: params.app_name.to_string(),
        phase: "retrying".into(),
        success: None,
        detail: stage2_msg.into(),
        dry_run: false,
    });
    if let Err(e) = run_lghub_manager_stage(
        &sw_mgr,
        &["--silent", "--repair", "--save_settings"],
        Duration::from_secs(180),
        params.index,
        params.total,
        params.app_id,
        params.app_name,
        stage2_msg,
        on_progress,
    ) {
        return Some((false, e, false));
    }

    if let Some((still_ver, _)) = read_lghub_arp_state() {
        return Some((
            false,
            format!(
                "Logitech G HUB software manager could not replace active installation ({}) — close Logitech G HUB / run as Administrator and retry",
                still_ver
            ),
            false,
        ));
    }

    wait_for_other_winget_idle(Duration::from_secs(45));
    let install_args = vec![
        "install".to_string(),
        "--id".to_string(),
        "Logitech.GHUB".to_string(),
        "-e".to_string(),
        "--source".to_string(),
        "winget".to_string(),
        "--silent".to_string(),
        "--disable-interactivity".to_string(),
        "--accept-package-agreements".to_string(),
        "--accept-source-agreements".to_string(),
        "--force".to_string(),
    ];
    match run_command_with_timeout("winget", &install_args, Duration::from_secs(480)) {
        Ok((inst_code, inst_text)) => {
            let (inst_ok, _, inst_note) =
                classify_winget_exit(inst_code, PackageActionKind::Install, &inst_text);
            let reboot_req = is_reboot_exit_code(PackageManagerKind::Winget, inst_code);
            if inst_ok {
                if let Some((new_ver, _)) = read_lghub_arp_state() {
                    return Some((
                        true,
                        format!(
                            "Logitech G HUB clean-upgraded ({} -> {})",
                            before_ver, new_ver
                        ),
                        reboot_req,
                    ));
                }
            }
            let inst_tag = format_exit_note(inst_code, inst_note);
            let inst_snip = format_tail_snippet(&inst_text, 360);
            let summary = match (inst_tag.is_empty(), inst_snip.is_empty()) {
                (true, true) => String::new(),
                (false, true) => inst_tag,
                (true, false) => inst_snip,
                (false, false) => format!("{} — {}", inst_tag, inst_snip),
            };
            Some((inst_ok, summary, reboot_req))
        }
        Err(e) => Some((false, e, false)),
    }
}

fn run_package_command_with_retries<F>(
    params: PackageRetryParams<'_>,
    on_progress: &mut F,
) -> (bool, String, bool)
where
    F: FnMut(PackageProgressUpdate),
{
    #[cfg(windows)]
    if params.manager == PackageManagerKind::Winget
        && params.action == PackageActionKind::Upgrade
        && params.uninstall_id.eq_ignore_ascii_case("Logitech.GHUB")
    {
        if let Some(res) = upgrade_logitech_ghub_silent(&params, on_progress) {
            return res;
        }
    }

    let max_attempts = 3usize;
    let mut final_ok = false;
    let mut final_output = String::new();
    let mut used_force = false;
    let mut last_was_msi_busy = false;
    let mut pkg_reboot_required = false;

    for attempt in 1..=max_attempts {
        if attempt > 1 {
            let detail = if used_force {
                format!(
                    "Retrying {} with --force (attempt {}/{}) after portable uninstall failure...",
                    params.app_name, attempt, max_attempts
                )
            } else {
                format!(
                    "Retrying {} (attempt {}/{}) after MSI/file lock pause...",
                    params.app_name, attempt, max_attempts
                )
            };
            on_progress(PackageProgressUpdate {
                index: params.index,
                total: params.total,
                app_id: params.app_id.to_string(),
                app_name: params.app_name.to_string(),
                phase: "retrying".into(),
                success: None,
                detail,
                dry_run: false,
            });
            if used_force {
                std::thread::sleep(Duration::from_millis(500));
            } else if last_was_msi_busy {
                if matches!(params.manager, PackageManagerKind::Winget | PackageManagerKind::Choco) {
                    wait_for_msi_idle(Duration::from_secs(45));
                }
                std::thread::sleep(Duration::from_secs(2));
            } else {
                let backoff_secs = if attempt == 2 { 3 } else { 6 };
                std::thread::sleep(Duration::from_secs(backoff_secs));
            }
        }

        if params.manager == PackageManagerKind::Winget {
            wait_for_other_winget_idle(Duration::from_secs(45));
        }

        let mut attempt_args = params.args.to_vec();
        if used_force && !attempt_args.iter().any(|a| a == "--force") {
            attempt_args.push("--force".to_string());
        }

        match run_command_with_timeout(params.prog, &attempt_args, Duration::from_secs(480)) {
            Ok((code, text)) => {
                let (ok, should_retry, note) = match params.manager {
                    PackageManagerKind::Winget => classify_winget_exit(code, params.action, &text),
                    PackageManagerKind::Choco => classify_choco_exit(code, &text),
                    PackageManagerKind::Scoop => (code == Some(0), false, None),
                };
                if is_reboot_exit_code(params.manager, code) {
                    pkg_reboot_required = true;
                }
                last_was_msi_busy = matches!(code, Some(1618))
                    || code == Some(0x8007_0652u32 as i32)
                    || code == Some(0x8A15_0102u32 as i32)
                    || note.is_some_and(|n| n.contains("MSI"));

                let exit_tag = format_exit_note(code, note);
                let snippet = format_tail_snippet(&text, 360);
                final_output = match (exit_tag.is_empty(), snippet.is_empty()) {
                    (true, true) => String::new(),
                    (false, true) => exit_tag,
                    (true, false) => snippet,
                    (false, false) => format!("{} — {}", exit_tag, snippet),
                };
                final_ok = ok;

                let portable_symlink_dir = code == Some(0x8A15_0055u32 as i32);
                let portable_err = params.manager == PackageManagerKind::Winget
                    && params.action == PackageActionKind::Upgrade
                    && (is_portable_uninstall_error(code, &text) || portable_symlink_dir);

                if !ok && portable_err {
                    if !used_force && !portable_symlink_dir && attempt < max_attempts {
                        used_force = true;
                        continue;
                    }
                    on_progress(PackageProgressUpdate {
                        index: params.index,
                        total: params.total,
                        app_id: params.app_id.to_string(),
                        app_name: params.app_name.to_string(),
                        phase: "retrying".into(),
                        success: None,
                        detail: format!(
                            "Reinstalling portable package {} cleanly (--force)...",
                            params.app_name
                        ),
                        dry_run: false,
                    });
                    wait_for_other_winget_idle(Duration::from_secs(45));
                    let uninstall_args = vec![
                        "uninstall".to_string(),
                        "--id".to_string(),
                        params.uninstall_id.to_string(),
                        "-e".to_string(),
                        "--source".to_string(),
                        "winget".to_string(),
                        "--silent".to_string(),
                        "--disable-interactivity".to_string(),
                        "--accept-source-agreements".to_string(),
                        "--force".to_string(),
                    ];
                    let _ = run_command_with_timeout(
                        "winget",
                        &uninstall_args,
                        Duration::from_secs(120),
                    );
                    wait_for_other_winget_idle(Duration::from_secs(45));
                    let install_args = vec![
                        "install".to_string(),
                        "--id".to_string(),
                        params.uninstall_id.to_string(),
                        "-e".to_string(),
                        "--source".to_string(),
                        "winget".to_string(),
                        "--silent".to_string(),
                        "--disable-interactivity".to_string(),
                        "--accept-package-agreements".to_string(),
                        "--accept-source-agreements".to_string(),
                        "--force".to_string(),
                    ];
                    match run_command_with_timeout(
                        "winget",
                        &install_args,
                        Duration::from_secs(480),
                    ) {
                        Ok((inst_code, inst_text)) => {
                            let (inst_ok, _, inst_note) = classify_winget_exit(
                                inst_code,
                                PackageActionKind::Install,
                                &inst_text,
                            );
                            if is_reboot_exit_code(PackageManagerKind::Winget, inst_code) {
                                pkg_reboot_required = true;
                            }
                            let inst_tag = format_exit_note(inst_code, inst_note);
                            let inst_snip = format_tail_snippet(&inst_text, 360);
                            let summary = match (inst_tag.is_empty(), inst_snip.is_empty()) {
                                (true, true) => String::new(),
                                (false, true) => inst_tag,
                                (true, false) => inst_snip,
                                (false, false) => format!("{} — {}", inst_tag, inst_snip),
                            };
                            final_ok = inst_ok;
                            final_output = if inst_ok {
                                if summary.is_empty() {
                                    "Recovered via clean uninstall --force + install --force"
                                        .to_string()
                                } else {
                                    format!("Recovered via --force reinstall — {}", summary)
                                }
                            } else {
                                format!(
                                    "{} — Close running app or run 'winget uninstall --id {} --force' then reinstall",
                                    summary, params.uninstall_id
                                )
                            };
                        }
                        Err(e) => {
                            final_ok = false;
                            final_output = format!(
                                "{} — Close running app or run 'winget uninstall --id {} --force' then reinstall",
                                e, params.uninstall_id
                            );
                        }
                    }
                    break;
                }

                if ok || !should_retry || attempt == max_attempts {
                    break;
                }
            }
            Err(e) => {
                final_ok = false;
                final_output = e;
                break;
            }
        }
    }

    (final_ok, final_output, pkg_reboot_required)
}

pub fn execute_package_batch(
    app_ids: &[String],
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    manifest: &AppsManifest,
) -> PackageExecutionResult {
    execute_package_batch_with_progress(app_ids, manager, action, dry_run, manifest, |_| {})
}

pub fn execute_package_batch_with_progress<F>(
    app_ids: &[String],
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    manifest: &AppsManifest,
    mut on_progress: F,
) -> PackageExecutionResult
where
    F: FnMut(PackageProgressUpdate),
{
    let mut logs = Vec::new();
    let mut succeeded = 0usize;
    let mut skipped_or_failed = 0usize;
    let mut reboot_packages = Vec::new();
    let reboot_before = if dry_run {
        false
    } else {
        probe_windows_reboot_markers()
    };
    let mut watchdog = ShutdownAbortWatchdog::start(!dry_run);

    // Preserve user queue order while deduplicating IDs.
    let mut seen: HashSet<&str> = HashSet::new();
    let mut ordered_ids: Vec<&String> = Vec::new();
    for id in app_ids {
        if seen.insert(id.as_str()) {
            ordered_ids.push(id);
        }
    }

    let total = ordered_ids.len();
    for (idx, id) in ordered_ids.into_iter().enumerate() {
        let index = idx + 1;
        let Some(app) = manifest.apps.iter().find(|a| a.id == *id) else {
            skipped_or_failed += 1;
            let detail = format!("Unknown app id '{}'", id);
            logs.push(PackageStepLog {
                app_id: id.clone(),
                command_line: format!("Lookup '{}'", id),
                success: false,
                dry_run,
                output: detail.clone(),
                reboot_required: false,
                self_updater_noop: false,
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: id.clone(),
                app_name: id.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        };

        on_progress(PackageProgressUpdate {
            index,
            total,
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Processing {} ({}/{})", app.name, index, total),
            dry_run,
        });

        let Some((prog, args)) = build_package_command(app, manager, action) else {
            skipped_or_failed += 1;
            let detail = "No package ID for selected manager".to_string();
            logs.push(PackageStepLog {
                app_id: app.id.clone(),
                command_line: format!("{:?} not mapped for {}", manager, app.name),
                success: false,
                dry_run,
                output: detail.clone(),
                reboot_required: false,
                self_updater_noop: false,
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                phase: "done".into(),
                success: Some(false),
                detail,
                dry_run,
            });
            continue;
        };

        let cmd_str = format!("{} {}", prog, args.join(" "));
        if dry_run {
            succeeded += 1;
            let output = "Simulated without modifying installed apps".to_string();
            logs.push(PackageStepLog {
                app_id: app.id.clone(),
                command_line: format!("[DRY-RUN] {}", cmd_str),
                success: true,
                dry_run: true,
                output: output.clone(),
                reboot_required: false,
                self_updater_noop: false,
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                phase: "done".into(),
                success: Some(true),
                detail: format!("[DRY-RUN] {} — {}", cmd_str, output),
                dry_run: true,
            });
            continue;
        }

        if matches!(manager, PackageManagerKind::Winget | PackageManagerKind::Choco) {
            wait_for_msi_idle(Duration::from_secs(25));
        }

        let uninstall_id = app.winget_id.as_deref().unwrap_or(&app.id);
        let (final_ok, final_output, pkg_reboot) = run_package_command_with_retries(
            PackageRetryParams {
                prog: &prog,
                args: &args,
                manager,
                action,
                uninstall_id,
                index,
                total,
                app_id: &app.id,
                app_name: &app.name,
            },
            &mut on_progress,
        );

        if final_ok {
            succeeded += 1;
        } else {
            skipped_or_failed += 1;
        }
        if pkg_reboot {
            reboot_packages.push(app.name.clone());
        }

        logs.push(PackageStepLog {
            app_id: app.id.clone(),
            command_line: cmd_str.clone(),
            success: final_ok,
            dry_run: false,
            output: final_output.clone(),
            reboot_required: pkg_reboot,
            self_updater_noop: false,
        });
        on_progress(PackageProgressUpdate {
            index,
            total,
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            phase: "done".into(),
            success: Some(final_ok),
            detail: if final_output.is_empty() {
                cmd_str
            } else {
                format!("{} — {}", cmd_str, final_output)
            },
            dry_run: false,
        });
    }

    let reboot_intercepted = watchdog.stop_and_check();
    let reboot_after = if dry_run {
        false
    } else {
        probe_windows_reboot_markers()
    };
    let reboot_required =
        !reboot_packages.is_empty() || reboot_intercepted || (!reboot_before && reboot_after);

    PackageExecutionResult {
        dry_run,
        succeeded,
        skipped_or_failed,
        logs,
        reboot_required,
        reboot_packages,
        reboot_intercepted,
        remaining_upgrades: None,
    }
}

pub fn is_valid_winget_id(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.len() < 3 || trimmed.len() > 128 || !trimmed.contains('.') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

fn find_column_char_offset(header_line: &str, candidates: &[&str]) -> Option<usize> {
    let lower = header_line.to_lowercase();
    for cand in candidates {
        if let Some(byte_pos) = lower.find(cand) {
            return Some(lower[..byte_pos].chars().count());
        }
    }
    None
}

pub fn is_logitech_ghub_same_release(installed: &str, available: &str) -> bool {
    let inst_t = installed.trim();
    let avail_t = available.trim();
    if inst_t.is_empty() || avail_t.is_empty() {
        return false;
    }
    if inst_t.eq_ignore_ascii_case(avail_t) {
        return true;
    }
    let parse = |s: &str| -> Option<(u32, u32, u64)> {
        let mut it = s.split('.');
        let y = it.next()?.parse::<u32>().ok()?;
        let m = it.next()?.parse::<u32>().ok()?;
        let b = it.next()?.parse::<u64>().ok()?;
        if it.next().is_some() {
            return None;
        }
        Some((y, m, b))
    };
    let (Some((iy, im, ib)), Some((ay, am, ab))) = (parse(inst_t), parse(avail_t)) else {
        return false;
    };
    iy == ay && im == am && ab >= ib && (ab - ib) <= 2
}

pub fn parse_winget_upgrade_output(stdout: &str, manifest: &AppsManifest) -> Vec<OutdatedPackageEntry> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l).trim_end())
        .collect();

    let sep_idx = lines.iter().position(|l| {
        let t = l.trim();
        t.len() >= 10 && t.chars().all(|c| c == '-')
    });

    let Some(sep_pos) = sep_idx else {
        return Vec::new();
    };
    let header_line = sep_pos
        .checked_sub(1)
        .and_then(|i| lines.get(i).copied())
        .unwrap_or("");

    let id_col = find_column_char_offset(header_line, &[" id ", "\tid ", " id\t"]);
    let ver_col = find_column_char_offset(header_line, &["version", "versión"]);
    let avail_col = find_column_char_offset(header_line, &["available", "disponible"]);
    let src_col = find_column_char_offset(header_line, &["source", "origen"]);

    let mut out = Vec::new();
    for raw_line in lines.iter().skip(sep_pos + 1) {
        let line = raw_line.trim_end();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        if low.contains("upgrades available")
            || low.contains("actualizaciones disponibles")
            || low.contains("no installed package")
            || low.contains("ningún paquete")
        {
            continue;
        }

        let parsed: Option<(String, String, String, String)> = if let (
            Some(idc),
            Some(vc),
            Some(ac),
        ) = (id_col, ver_col, avail_col)
        {
            let chars: Vec<char> = line.chars().collect();
            let id_start = idc + 1;
            if chars.len() > ac {
                let slice = |s: usize, e: usize| -> String {
                    let s = s.min(chars.len());
                    let e = e.min(chars.len());
                    chars[s..e].iter().collect::<String>().trim().to_string()
                };
                let name = slice(0, id_start);
                let wid = slice(id_start, vc);
                let inst = slice(vc, ac);
                let avail_end = src_col.unwrap_or(chars.len());
                let avail = slice(ac, avail_end);
                Some((name, wid, inst, avail))
            } else {
                None
            }
        } else {
            None
        };

        let (name, winget_id, installed_version, available_version) = match parsed {
            Some((n, w, i, a)) if is_valid_winget_id(&w) && !a.is_empty() => (n, w, i, a),
            _ => {
                // Whitespace fallback from the right (Name ... <Id> <Version> <Available> [winget])
                let mut toks: Vec<&str> = trimmed.split_whitespace().collect();
                if toks.last().is_some_and(|t| t.eq_ignore_ascii_case("winget")) {
                    toks.pop();
                }
                if toks.len() < 4 {
                    continue;
                }
                let avail = toks.pop().unwrap_or("").to_string();
                let inst = toks.pop().unwrap_or("").to_string();
                let wid = toks.pop().unwrap_or("").to_string();
                if !is_valid_winget_id(&wid) || avail.is_empty() {
                    continue;
                }
                (toks.join(" "), wid, inst, avail)
            }
        };

        if winget_id.ends_with('…') {
            continue;
        }
        if winget_id.eq_ignore_ascii_case("Logitech.GHUB")
            && is_logitech_ghub_same_release(&installed_version, &available_version)
        {
            continue;
        }

        let catalog_app_id = manifest
            .apps
            .iter()
            .find(|a| {
                a.winget_id
                    .as_ref()
                    .is_some_and(|w| w.eq_ignore_ascii_case(&winget_id))
            })
            .map(|a| a.id.clone());

        out.push(OutdatedPackageEntry {
            name: if name.is_empty() { winget_id.clone() } else { name },
            winget_id,
            installed_version,
            available_version,
            catalog_app_id,
        });
    }

    out
}

pub fn check_winget_upgrades(manifest: &AppsManifest) -> Result<Vec<OutdatedPackageEntry>, String> {
    let args = vec![
        "upgrade".to_string(),
        "--source".to_string(),
        "winget".to_string(),
        "--accept-source-agreements".to_string(),
        "--disable-interactivity".to_string(),
    ];
    let (code, text) = run_command_with_timeout("winget", &args, Duration::from_secs(60))?;
    if !matches!(code, Some(0) | None) && text.to_ascii_lowercase().contains("failed") {
        return Err(format!("winget upgrade check failed: {}", format_tail_snippet(&text, 200)));
    }
    Ok(parse_winget_upgrade_output(&text, manifest))
}

pub fn upgrade_winget_ids_with_progress<F>(
    winget_ids: &[String],
    dry_run: bool,
    manifest: &AppsManifest,
    mut on_progress: F,
) -> PackageExecutionResult
where
    F: FnMut(PackageProgressUpdate),
{
    let mut unique_ids = Vec::new();
    for raw in winget_ids {
        let trimmed = raw.trim().to_string();
        if !trimmed.is_empty() && !unique_ids.contains(&trimmed) {
            unique_ids.push(trimmed);
        }
    }

    let total = unique_ids.len();
    let mut logs = Vec::new();
    let mut succeeded = 0usize;
    let mut skipped_or_failed = 0usize;
    let mut reboot_packages = Vec::new();
    let reboot_before = if dry_run {
        false
    } else {
        probe_windows_reboot_markers()
    };
    let mut watchdog = ShutdownAbortWatchdog::start(!dry_run);
    let before_versions: std::collections::HashMap<String, String> = if dry_run {
        std::collections::HashMap::new()
    } else {
        check_winget_upgrades(manifest)
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.winget_id.to_ascii_lowercase(), e.installed_version))
            .collect()
    };

    for (idx, wid) in unique_ids.iter().enumerate() {
        let index = idx + 1;
        if !is_valid_winget_id(wid) {
            skipped_or_failed += 1;
            let msg = format!("Invalid WinGet package identifier '{}'", wid);
            logs.push(PackageStepLog {
                app_id: wid.clone(),
                command_line: String::new(),
                success: false,
                dry_run,
                output: msg.clone(),
                reboot_required: false,
                self_updater_noop: false,
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: wid.clone(),
                app_name: wid.clone(),
                phase: "done".into(),
                success: Some(false),
                detail: msg,
                dry_run,
            });
            continue;
        }

        let args = vec![
            "upgrade".to_string(),
            "--id".to_string(),
            wid.clone(),
            "-e".to_string(),
            "--source".to_string(),
            "winget".to_string(),
            "--silent".to_string(),
            "--disable-interactivity".to_string(),
            "--accept-package-agreements".to_string(),
            "--accept-source-agreements".to_string(),
        ];
        let cmd_str = format!("winget {}", args.join(" "));

        on_progress(PackageProgressUpdate {
            index,
            total,
            app_id: wid.clone(),
            app_name: wid.clone(),
            phase: "starting".into(),
            success: None,
            detail: cmd_str.clone(),
            dry_run,
        });

        if !dry_run && idx > 0 {
            // Brief cooldown between packages so Defender / Windows Installer release file locks
            std::thread::sleep(Duration::from_millis(1500));
        }

        if dry_run {
            succeeded += 1;
            logs.push(PackageStepLog {
                app_id: wid.clone(),
                command_line: format!("[DRY-RUN] {}", cmd_str),
                success: true,
                dry_run: true,
                output: format!("[DRY-RUN] Ready: {}", cmd_str),
                reboot_required: false,
                self_updater_noop: false,
            });
            on_progress(PackageProgressUpdate {
                index,
                total,
                app_id: wid.clone(),
                app_name: wid.clone(),
                phase: "done".into(),
                success: Some(true),
                detail: format!("[DRY-RUN] Ready: {}", cmd_str),
                dry_run: true,
            });
            continue;
        }

        wait_for_msi_idle(Duration::from_secs(25));
        let (final_ok, final_output, pkg_reboot) = run_package_command_with_retries(
            PackageRetryParams {
                prog: "winget",
                args: &args,
                manager: PackageManagerKind::Winget,
                action: PackageActionKind::Upgrade,
                uninstall_id: wid,
                index,
                total,
                app_id: wid,
                app_name: wid,
            },
            &mut on_progress,
        );

        if final_ok {
            succeeded += 1;
        } else {
            skipped_or_failed += 1;
        }
        if pkg_reboot {
            reboot_packages.push(wid.clone());
        }

        logs.push(PackageStepLog {
            app_id: wid.clone(),
            command_line: cmd_str.clone(),
            success: final_ok,
            dry_run: false,
            output: final_output.clone(),
            reboot_required: pkg_reboot,
            self_updater_noop: false,
        });
        on_progress(PackageProgressUpdate {
            index,
            total,
            app_id: wid.clone(),
            app_name: wid.clone(),
            phase: "done".into(),
            success: Some(final_ok),
            detail: if final_output.is_empty() { cmd_str } else { final_output },
            dry_run: false,
        });
    }

    let remaining_upgrades = if dry_run {
        None
    } else if let Ok(fresh) = check_winget_upgrades(manifest) {
        for log in &mut logs {
            if log.success && !log.reboot_required {
                if let Some(still) = fresh
                    .iter()
                    .find(|e| e.winget_id.eq_ignore_ascii_case(&log.app_id))
                {
                    let version_unchanged = before_versions
                        .get(&log.app_id.to_ascii_lowercase())
                        .map(|prev| prev == &still.installed_version)
                        .unwrap_or(true);
                    if version_unchanged {
                        log.success = false;
                        log.self_updater_noop = true;
                        succeeded = succeeded.saturating_sub(1);
                        skipped_or_failed += 1;
                        log.output = format!(
                            "Installer exited 0 without updating version ({} -> {}). App uses an internal updater — open the app to update.",
                            still.installed_version, still.available_version
                        );
                    }
                }
            }
        }
        Some(fresh)
    } else {
        None
    };

    let reboot_intercepted = watchdog.stop_and_check();
    let reboot_after = if dry_run {
        false
    } else {
        probe_windows_reboot_markers()
    };
    let reboot_required =
        !reboot_packages.is_empty() || reboot_intercepted || (!reboot_before && reboot_after);

    PackageExecutionResult {
        dry_run,
        succeeded,
        skipped_or_failed,
        logs,
        reboot_required,
        reboot_packages,
        reboot_intercepted,
        remaining_upgrades,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedAppSelection {
    pub schema_version: u32,
    pub app_ids: Vec<String>,
}

pub fn export_app_selection_json(app_ids: &[String]) -> Result<String, String> {
    let mut clean = Vec::new();
    for id in app_ids {
        let t = id.trim().to_string();
        if !t.is_empty() && !clean.contains(&t) {
            clean.push(t);
        }
    }
    serde_json::to_string_pretty(&ExportedAppSelection {
        schema_version: 1,
        app_ids: clean,
    })
    .map_err(|e| e.to_string())
}

pub fn import_app_selection_json(raw: &str, manifest: &AppsManifest) -> Result<Vec<String>, String> {
    let parsed: ExportedAppSelection = serde_json::from_str(raw.trim())
        .map_err(|e| format!("Invalid App Hub export JSON: {}", e))?;
    let valid_ids: HashSet<&str> = manifest.apps.iter().map(|a| a.id.as_str()).collect();
    let mut matched = Vec::new();
    for id in parsed.app_ids {
        if valid_ids.contains(id.as_str()) && !matched.contains(&id) {
            matched.push(id);
        }
    }
    if matched.is_empty() {
        return Err("No valid catalog app IDs found in imported file.".into());
    }
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn apps_manifest_integrity_and_packs_valid() {
        let manifest = load_embedded_apps_manifest().expect("apps.json parses");
        assert!(
            manifest.apps.len() >= 300,
            "Expected at least 300 apps, got {}",
            manifest.apps.len()
        );
        assert!(
            manifest.packs.len() >= 12,
            "Expected at least 12 packs, got {}",
            manifest.packs.len()
        );

        let valid_categories: BTreeSet<&str> = [
            "browsers",
            "communications",
            "development",
            "document",
            "games",
            "multimedia",
            "utilities",
            "drivers_hardware",
            "system_privacy",
            "runtimes_ms",
        ]
        .into_iter()
        .collect();

        let valid_footprints: BTreeSet<&str> =
            ["minimal", "low", "medium", "heavy"].into_iter().collect();

        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for app in &manifest.apps {
            assert!(
                ids.insert(app.id.as_str()),
                "Duplicate app id '{}'",
                app.id
            );
            assert!(
                valid_categories.contains(app.category.as_str()),
                "Invalid category '{}' for app '{}'",
                app.category,
                app.id
            );
            assert!(
                app.icon.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
                "Missing icon filename for app '{}'",
                app.id
            );
            assert!(
                app.ram_estimate
                    .as_deref()
                    .map(|s| !s.is_empty())
                    .unwrap_or(false),
                "Missing ram_estimate for app '{}'",
                app.id
            );
            assert!(
                app.footprint
                    .as_deref()
                    .map(|f| valid_footprints.contains(f))
                    .unwrap_or(false),
                "Invalid footprint for app '{}'",
                app.id
            );
            assert!(
                app.winget_id.is_some() || app.choco_id.is_some() || app.scoop_id.is_some(),
                "App '{}' has no package manager ID",
                app.id
            );
        }

        for pack in &manifest.packs {
            assert!(!pack.app_ids.is_empty());
            for id in &pack.app_ids {
                assert!(ids.contains(id.as_str()), "Broken app id '{}' in pack '{}'", id, pack.id);
            }
            let tiers = pack
                .tiers
                .as_ref()
                .unwrap_or_else(|| panic!("Pack '{}' missing tiers (lite/base/full)", pack.id));
            assert!(
                tiers.lite.len() < tiers.base.len() && tiers.base.len() < tiers.full.len(),
                "Pack '{}' tiers must satisfy lite < base < full ({} < {} < {})",
                pack.id,
                tiers.lite.len(),
                tiers.base.len(),
                tiers.full.len()
            );
            for (tier_name, tier_list) in [
                ("lite", &tiers.lite),
                ("base", &tiers.base),
                ("full", &tiers.full),
            ] {
                let mut seen_tier: BTreeSet<&str> = BTreeSet::new();
                for id in tier_list {
                    assert!(
                        ids.contains(id.as_str()),
                        "Broken app id '{}' in pack '{}' tier '{}'",
                        id,
                        pack.id,
                        tier_name
                    );
                    assert!(
                        seen_tier.insert(id.as_str()),
                        "Duplicate app id '{}' in pack '{}' tier '{}'",
                        id,
                        pack.id,
                        tier_name
                    );
                }
            }
        }

        for req_id in ["lol_las", "valorant_latam", "directx_runtime"] {
            let entry = manifest
                .apps
                .iter()
                .find(|a| a.id == req_id)
                .unwrap_or_else(|| panic!("Missing required app '{}'", req_id));
            assert!(
                entry.winget_id.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
                "App '{}' missing winget_id",
                req_id
            );
        }
    }

    #[test]
    fn command_builder_and_dry_run_batch() {
        let manifest = load_embedded_apps_manifest().unwrap();
        let firefox = manifest.apps.iter().find(|a| a.id == "firefox").unwrap();

        let (prog, args) = build_package_command(firefox, PackageManagerKind::Winget, PackageActionKind::Install).unwrap();
        assert_eq!(prog, "winget");
        assert!(args.contains(&"Mozilla.Firefox".to_string()));
        assert!(args.contains(&"--source".to_string()));
        assert!(args.contains(&"winget".to_string()));
        assert!(args.contains(&"--silent".to_string()));
        assert!(args.contains(&"--disable-interactivity".to_string()));

        let (_, uninstall_args) =
            build_package_command(firefox, PackageManagerKind::Winget, PackageActionKind::Uninstall).unwrap();
        assert!(!uninstall_args.contains(&"--source".to_string()));

        let res = execute_package_batch(
            &["firefox".into(), "7zip".into()],
            PackageManagerKind::Scoop,
            PackageActionKind::Install,
            true,
            &manifest,
        );
        assert!(res.dry_run);
        assert_eq!(res.succeeded, 2);
        assert!(res.logs.iter().all(|l| l.command_line.starts_with("[DRY-RUN] scoop install")));
    }

    #[test]
    fn winget_exit_classification_and_progress_order() {
        assert_eq!(
            classify_winget_exit(Some(0), PackageActionKind::Install, ""),
            (true, false, None)
        );
        assert_eq!(
            classify_winget_exit(Some(-1978334963), PackageActionKind::Install, ""),
            (true, false, Some("Already installed / up to date"))
        );
        assert_eq!(
            classify_winget_exit(Some(-1978335189), PackageActionKind::Upgrade, ""),
            (true, false, Some("Already installed / up to date"))
        );
        assert_eq!(
            classify_winget_exit(Some(1618), PackageActionKind::Install, "Error 1618"),
            (false, true, Some("Transient MSI/download error"))
        );
        assert_eq!(
            classify_winget_exit(Some(5), PackageActionKind::Install, "Access denied"),
            (false, false, None)
        );

        let manifest = load_embedded_apps_manifest().unwrap();
        let mut events = Vec::new();
        let res = execute_package_batch_with_progress(
            &["vlc".into(), "firefox".into(), "vlc".into()],
            PackageManagerKind::Winget,
            PackageActionKind::Install,
            true,
            &manifest,
            |ev| events.push(ev),
        );
        assert_eq!(res.succeeded, 2);
        assert_eq!(res.logs[0].app_id, "vlc");
        assert_eq!(res.logs[1].app_id, "firefox");
        assert_eq!(events.len(), 4);
        assert_eq!(events[0].phase, "starting");
        assert_eq!(events[0].index, 1);
        assert_eq!(events[0].total, 2);
        assert_eq!(events[1].phase, "done");
        assert_eq!(events[2].app_id, "firefox");
        assert_eq!(events[3].success, Some(true));
    }

    #[test]
    fn winget_exact_token_matching_avoids_substring_false_positives() {
        let manifest = load_embedded_apps_manifest().unwrap();
        let fake_stdout = "\
Name               Id                        Version   Source
--------------------------------------------------------------
Firefox ESR        Mozilla.Firefox.ESR       128.0     winget
GitHub Desktop     Git.GitHubDesktop         3.4.0     winget
";
        let matched = match_winget_list_output(fake_stdout, &manifest);
        assert!(
            !matched.contains(&"firefox".to_string()),
            "Substring false positive: Mozilla.Firefox.ESR matched firefox!"
        );
        assert!(
            !matched.contains(&"git".to_string()),
            "Substring false positive: Git.GitHubDesktop matched git!"
        );

        let exact_stdout = "Firefox   Mozilla.Firefox   130.0   winget\nGit   Git.Git   2.46.0   winget\n";
        let matched_exact = match_winget_list_output(exact_stdout, &manifest);
        assert!(matched_exact.contains(&"firefox".to_string()));
        assert!(matched_exact.contains(&"git".to_string()));
    }

    #[test]
    fn ola2_package_hub_exit_classification_and_export_matching() {
        assert_eq!(
            classify_winget_exit(
                Some(1603),
                PackageActionKind::Install,
                "Downloading installer...\nVerifying hash...\nInstaller failed with fatal error"
            ),
            (false, false, None)
        );
        assert_eq!(
            classify_winget_exit(Some(3010), PackageActionKind::Install, ""),
            (true, false, Some("Installed (reboot required to finish)"))
        );
        assert_eq!(
            classify_winget_exit(Some(1641), PackageActionKind::Install, ""),
            (true, false, Some("Installed (reboot required to finish)"))
        );
        assert_eq!(
            classify_winget_exit(
                Some(0x8A15_0109u32 as i32),
                PackageActionKind::Install,
                ""
            ),
            (true, false, Some("Installed (reboot required to finish)"))
        );
        assert_eq!(
            classify_winget_exit(
                Some(0x8A15_002Cu32 as i32),
                PackageActionKind::Install,
                ""
            ),
            (false, false, None)
        );
        assert_eq!(
            classify_winget_exit(
                Some(0x8A15_010Eu32 as i32),
                PackageActionKind::Install,
                ""
            ),
            (true, false, Some("Already installed / up to date"))
        );
        assert_eq!(
            classify_winget_exit(
                Some(0x8A15_0014u32 as i32),
                PackageActionKind::Uninstall,
                ""
            ),
            (true, false, Some("Already uninstalled"))
        );
        assert_eq!(
            classify_winget_exit(
                Some(0x8A15_0011u32 as i32),
                PackageActionKind::Install,
                ""
            ),
            (false, false, Some("Installer hash mismatch in WinGet manifest"))
        );

        assert_eq!(
            classify_choco_exit(Some(3010), ""),
            (true, false, Some("Installed (reboot required to finish)"))
        );
        assert_eq!(
            classify_choco_exit(Some(1618), ""),
            (false, true, Some("Transient MSI/download error"))
        );
        assert_eq!(classify_choco_exit(Some(1), "fatal"), (false, false, None));

        let manifest = load_embedded_apps_manifest().unwrap();
        let export_exact = r#"{"Sources":[{"Packages":[{"PackageIdentifier":"Mozilla.Firefox"},{"PackageIdentifier":"Mozilla.Firefox.ESR"}]}]}"#;
        let matched_export = match_winget_export_json(export_exact, &manifest);
        assert!(matched_export.contains(&"firefox".to_string()));

        let export_esr_only =
            r#"{"Sources":[{"Packages":[{"PackageIdentifier":"Mozilla.Firefox.ESR"}]}]}"#;
        let matched_esr = match_winget_export_json(export_esr_only, &manifest);
        assert!(!matched_esr.contains(&"firefox".to_string()));

        // Short <20 char truncated prefix must NOT match arbitrarily, whereas >=20 char unambiguous prefix works if present
        let short_trunc = "Firefox   Mozilla.Fire…   130.0   winget\n";
        assert!(!match_winget_list_output(short_trunc, &manifest).contains(&"firefox".to_string()));

        assert_eq!(
            format_tail_snippet("progress\r- \r|\rActual error line", 40),
            "Actual error line"
        );

        // Phase 2 tests: WinGet upgrade parser, ID validator, export/import selection
        assert!(is_valid_winget_id("Mozilla.Firefox"));
        assert!(!is_valid_winget_id("bad;calc.exe"));
        assert!(!is_valid_winget_id("NoDotId"));

        let upgrade_stdout_en = "\
Name                  Id                  Version   Available  Source
----------------------------------------------------------------------
Mozilla Firefox       Mozilla.Firefox     130.0     133.0      winget
7-Zip                 7zip.7zip           24.08     24.09      winget
2 upgrades available.
";
        let upgrades = parse_winget_upgrade_output(upgrade_stdout_en, &manifest);
        assert_eq!(upgrades.len(), 2);
        assert_eq!(upgrades[0].winget_id, "Mozilla.Firefox");
        assert_eq!(upgrades[0].catalog_app_id.as_deref(), Some("firefox"));
        assert_eq!(upgrades[1].available_version, "24.09");

        let upgrade_stdout_es = "\
Nombre                Id                  Versión   Disponible Source
----------------------------------------------------------------------
Git                   Git.Git             2.46.0    2.47.1     winget
1 actualizaciones disponibles.
";
        let upgrades_es = parse_winget_upgrade_output(upgrade_stdout_es, &manifest);
        assert_eq!(upgrades_es.len(), 1);
        assert_eq!(upgrades_es[0].catalog_app_id.as_deref(), Some("git"));

        let exported = export_app_selection_json(&["firefox".into(), "vlc".into(), "firefox".into()]).unwrap();
        let imported = import_app_selection_json(&exported, &manifest).unwrap();
        assert_eq!(imported, vec!["firefox".to_string(), "vlc".to_string()]);

        // Hardened WinGet portable/elevation/sharing exit classification + batch upgrade dry-run
        assert_eq!(
            classify_winget_exit(Some(0x8A15_0055u32 as i32), PackageActionKind::Upgrade, ""),
            (false, false, Some("Portable symlink conflict in WinGet\\Links"))
        );
        assert_eq!(
            classify_winget_exit(Some(0x8A15_0056u32 as i32), PackageActionKind::Upgrade, ""),
            (false, false, Some("Installer prohibits running elevated as Administrator"))
        );
        assert_eq!(
            classify_winget_exit(Some(0x8A15_0057u32 as i32), PackageActionKind::Upgrade, ""),
            (
                false,
                true,
                Some("Portable package uninstall failed (locked, elevated scope mismatch, or stale entry)")
            )
        );
        assert_eq!(
            classify_winget_exit(
                Some(-1),
                PackageActionKind::Upgrade,
                "Iniciando instalación de paquete...\nNo se puede quitar el paquete portátil."
            ),
            (
                false,
                true,
                Some("Portable package uninstall failed (locked, elevated scope mismatch, or stale entry)")
            )
        );
        assert_eq!(
            classify_winget_exit(Some(0x8007_0020u32 as i32), PackageActionKind::Upgrade, ""),
            (false, true, Some("File temporarily locked by Defender or running app"))
        );

        let upgrade_stdout_es_tight = concat!(
            "Nombre                    Id                            Versión                       Disponible                    Origen\n",
            "--------------------------------------------------------------------------------------------------------------------------\n",
            "FFmpeg for yt-dlp         yt-dlp.FFmpeg                 N-127043-g5a54fcf75e-20260930 N-128251-g6d1bfd7689-20261031 winget\n",
            "LLVM MinGW (UCRT runtime) MartinStorsjo.LLVM-MinGW.UCRT 23.1.4-20261020               23.1.6-20261117               winget\n",
            "Logitech G HUB            Logitech.GHUB                 2026.7.1011216                2026.8.1032159                winget\n",
            "3 actualizaciones disponibles.\n"
        );
        let upgrades_es_tight = parse_winget_upgrade_output(upgrade_stdout_es_tight, &manifest);
        assert_eq!(upgrades_es_tight.len(), 3);
        assert_eq!(upgrades_es_tight[0].winget_id, "yt-dlp.FFmpeg");
        assert_eq!(upgrades_es_tight[0].installed_version, "N-127043-g5a54fcf75e-20260930");
        assert_eq!(upgrades_es_tight[0].available_version, "N-128251-g6d1bfd7689-20261031");
        assert_eq!(upgrades_es_tight[1].winget_id, "MartinStorsjo.LLVM-MinGW.UCRT");
        assert_eq!(upgrades_es_tight[1].installed_version, "23.1.4-20261020");
        assert_eq!(upgrades_es_tight[1].available_version, "23.1.6-20261117");
        assert_eq!(upgrades_es_tight[2].winget_id, "Logitech.GHUB");
        assert_eq!(upgrades_es_tight[2].installed_version, "2026.7.1011216");
        assert_eq!(upgrades_es_tight[2].available_version, "2026.8.1032159");
        let dry_upg = upgrade_winget_ids_with_progress(
            &["Mozilla.Firefox".into(), "bad;id".into()],
            true,
            &manifest,
            |_| {},
        );
        assert_eq!(dry_upg.succeeded, 1);
        assert_eq!(dry_upg.skipped_or_failed, 1);
        assert!(!dry_upg.reboot_required);

        assert_eq!(
            classify_winget_exit(Some(0x8A15_0102u32 as i32), PackageActionKind::Upgrade, ""),
            (
                false,
                true,
                Some("Another installation is already in progress (MSI 1618)")
            )
        );
        assert_eq!(
            classify_winget_exit(Some(0x8A15_010Au32 as i32), PackageActionKind::Upgrade, ""),
            (true, false, Some("Installed (reboot required to finish)"))
        );
        assert_eq!(
            classify_winget_exit(Some(0x8A15_0103u32 as i32), PackageActionKind::Upgrade, ""),
            (
                false,
                true,
                Some("Application files are in use — close the app and retry")
            )
        );
        assert_eq!(
            classify_winget_exit(Some(0x8A15_0108u32 as i32), PackageActionKind::Upgrade, ""),
            (
                false,
                false,
                Some("Pending Windows reboot is blocking this installer")
            )
        );
        assert!(is_reboot_exit_code(PackageManagerKind::Winget, Some(3010)));
        assert!(is_reboot_exit_code(PackageManagerKind::Winget, Some(1641)));
        assert!(is_reboot_exit_code(
            PackageManagerKind::Winget,
            Some(0x8A15_0109u32 as i32)
        ));
        assert!(is_reboot_exit_code(
            PackageManagerKind::Winget,
            Some(0x8A15_010Au32 as i32)
        ));
        assert!(!is_reboot_exit_code(PackageManagerKind::Winget, Some(0)));
        assert!(request_system_restart(true)
            .expect("dry run restart succeeds")
            .starts_with("[DRY-RUN]"));

        assert!(!is_logitech_ghub_same_release(
            "2026.7.1011216",
            "2026.8.1032159"
        ));
        assert!(is_logitech_ghub_same_release(
            "2026.8.1032158",
            "2026.8.1032159"
        ));
        assert!(!is_logitech_ghub_same_release(
            "2026.8.1032158",
            "2026.8.1040000"
        ));

        let ghub_same_release_stdout = concat!(
            "Nombre            Id            Versión         Disponible      Origen\n",
            "----------------------------------------------------------------------\n",
            "Logitech G HUB    Logitech.GHUB 2026.8.1032158  2026.8.1032159  winget\n",
            "1 actualizaciones disponibles.\n"
        );
        let parsed_same = parse_winget_upgrade_output(ghub_same_release_stdout, &manifest);
        assert!(
            parsed_same.is_empty(),
            "Wrapper vs depot 1-build offset for Logitech.GHUB should be filtered out"
        );
    }
}
