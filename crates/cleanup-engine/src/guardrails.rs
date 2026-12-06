use std::path::{Component, Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtectedPathError {
    #[error("Path traversal '..' rejected: {0}")]
    Traversal(String),
    #[error("Protected sacred path rejected: {0}")]
    SacredPath(String),
    #[error("Forbidden anti-myth path rejected: {0}")]
    ForbiddenMyth(String),
    #[error("Sensitive browser profile file rejected: {0}")]
    SensitiveBrowserData(String),
    #[error("Symlink or NTFS junction (reparse point) rejected: {0}")]
    ReparsePoint(String),
}

pub const IMMUTABLE_APPX_BLACKLIST: &[&str] = &[
    "microsoft.windowsstore",
    "microsoft.desktopappinstaller",
    "microsoft.vclibs",
    "microsoft.ui.xaml",
    "microsoft.net.native",
    "microsoft.sechealthui",
    "microsoft.windowsterminal",
    "windowsterminal",
    "microsoft.windowsnotepad",
    "windowsnotepad",
    "microsoft.screensketch",
    "screensketch",
    "microsoft.windowscalculator",
    "windowscalculator",
    "microsoft.microsoftedgewebview2runtime",
    "webview2",
];

const SACRED_FOLDER_NAMES: &[&str] = &[
    "desktop",
    "documents",
    "downloads",
    "pictures",
    "videos",
    "music",
    "onedrive",
    "saved games",
    ".ssh",
];

const SENSITIVE_BROWSER_FILENAMES: &[&str] = &[
    "cookies",
    "cookies.sqlite",
    "login data",
    "login data for account",
    "logins.json",
    "key4.db",
    "key3.db",
    "bookmarks",
    "bookmarks.bak",
    "history",
    "places.sqlite",
    "web data",
    "cert9.db",
    "local state",
];

#[cfg(windows)]
pub fn is_reparse_point(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
        }
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub fn is_reparse_point(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn normalize_for_match(p: &Path) -> String {
    let raw = p.to_string_lossy().replace('/', "\\");
    let stripped = raw
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| raw.strip_prefix(r"\\?\"))
        .unwrap_or(&raw);
    stripped.trim_end_matches('\\').to_ascii_lowercase()
}

pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", rest))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

struct DynamicEnvRoots {
    sys_root: Option<String>,
    program_files: Option<String>,
    program_files_x86: Option<String>,
    program_data: Option<String>,
    exact_user_containers: Vec<String>,
}

fn known_env_roots() -> &'static DynamicEnvRoots {
    static ENV_ROOTS: std::sync::OnceLock<DynamicEnvRoots> = std::sync::OnceLock::new();
    ENV_ROOTS.get_or_init(|| {
        let norm_env = |var: &str| -> Option<String> {
            std::env::var(var)
                .ok()
                .map(|v| normalize_for_match(Path::new(&v)))
                .filter(|v| !v.is_empty())
        };

        let mut exact_user_containers = Vec::new();
        for var in ["USERPROFILE", "LOCALAPPDATA", "APPDATA"] {
            if let Some(p) = norm_env(var) {
                exact_user_containers.push(p);
            }
        }
        if let Some(up) = norm_env("USERPROFILE") {
            exact_user_containers.push(format!(r"{}\appdata", up));
            exact_user_containers.push(format!(r"{}\appdata\locallow", up));
        }

        DynamicEnvRoots {
            sys_root: norm_env("SystemRoot").or_else(|| norm_env("WINDIR")),
            program_files: norm_env("ProgramFiles"),
            program_files_x86: norm_env("ProgramFiles(x86)"),
            program_data: norm_env("ProgramData"),
            exact_user_containers,
        }
    })
}

fn known_sacred_roots() -> &'static [String] {
    static SACRED_ROOTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    SACRED_ROOTS.get_or_init(|| {
        let mut roots = Vec::new();
        for d in [
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::download_dir(),
            dirs::picture_dir(),
            dirs::video_dir(),
            dirs::audio_dir(),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(canon) = std::fs::canonicalize(&d) {
                roots.push(normalize_for_match(&canon));
            }
            roots.push(normalize_for_match(&d));
        }
        if let Some(home) = dirs::home_dir() {
            for sub in ["OneDrive", "Saved Games", ".ssh"] {
                let p = home.join(sub);
                if let Ok(canon) = std::fs::canonicalize(&p) {
                    roots.push(normalize_for_match(&canon));
                }
                roots.push(normalize_for_match(&p));
            }
        }
        roots
    })
}

fn path_is_within(candidate: &str, root: &str) -> bool {
    if candidate == root {
        return true;
    }
    candidate
        .strip_prefix(root)
        .map(|rest| rest.starts_with('\\'))
        .unwrap_or(false)
}

fn check_normalized(norm: &str, original_display: &str) -> Result<(), ProtectedPathError> {
    let trimmed = norm.trim();
    if trimmed.is_empty() || trimmed.ends_with(':') {
        return Err(ProtectedPathError::SacredPath(original_display.to_string()));
    }

    // Require an explicit Windows drive root (e.g., `c:\...`), reject relative paths
    let nb = trimmed.as_bytes();
    let has_drive_root =
        nb.len() >= 4 && nb[0].is_ascii_alphabetic() && nb[1] == b':' && nb[2] == b'\\';
    if !has_drive_root {
        return Err(ProtectedPathError::SacredPath(original_display.to_string()));
    }

    // Drive-agnostic suffix from the first backslash (e.g. `\windows\system32`)
    let rel = &trimmed[2..];
    let env_roots = known_env_roots();

    let is_steam_htmlcache = path_is_within(rel, r"\program files (x86)\steam\config\htmlcache")
        || env_roots.program_files_x86.as_deref().is_some_and(|pf86| {
            path_is_within(trimmed, &format!(r"{}\steam\config\htmlcache", pf86))
        });

    if path_is_within(rel, r"\windows\prefetch")
        || trimmed.ends_with(r"\windows\prefetch")
        || env_roots
            .sys_root
            .as_deref()
            .is_some_and(|sr| path_is_within(trimmed, &format!(r"{}\prefetch", sr)))
    {
        return Err(ProtectedPathError::ForbiddenMyth(original_display.to_string()));
    }

    if path_is_within(rel, r"\windows\system32\driverstore")
        || trimmed.contains(r"\windows\system32\driverstore")
        || trimmed.ends_with(r"\driverstore")
        || env_roots
            .sys_root
            .as_deref()
            .is_some_and(|sr| path_is_within(trimmed, &format!(r"{}\system32\driverstore", sr)))
    {
        return Err(ProtectedPathError::ForbiddenMyth(original_display.to_string()));
    }

    let in_dynamic_sys = env_roots.sys_root.as_deref().is_some_and(|sr| {
        path_is_within(trimmed, &format!(r"{}\system32", sr))
            || path_is_within(trimmed, &format!(r"{}\syswow64", sr))
            || path_is_within(trimmed, &format!(r"{}\winsxs", sr))
            || trimmed == sr
    });
    let in_dynamic_pf = env_roots
        .program_files
        .as_deref()
        .is_some_and(|pf| path_is_within(trimmed, pf));
    let in_dynamic_pf86 = env_roots
        .program_files_x86
        .as_deref()
        .is_some_and(|pf86| path_is_within(trimmed, pf86) && !is_steam_htmlcache);
    let in_dynamic_pd = env_roots.program_data.as_deref().is_some_and(|pd| {
        trimmed == pd
            || path_is_within(trimmed, &format!(r"{}\winutilitydb", pd))
            || path_is_within(trimmed, &format!(r"{}\aegiswin", pd))
            || path_is_within(trimmed, &format!(r"{}\winforge", pd))
    });

    if path_is_within(rel, r"\windows\system32")
        || path_is_within(rel, r"\windows\syswow64")
        || path_is_within(rel, r"\windows\winsxs")
        || path_is_within(rel, r"\program files")
        || (path_is_within(rel, r"\program files (x86)") && !is_steam_htmlcache)
        || path_is_within(rel, r"\programdata\winutilitydb")
        || path_is_within(rel, r"\programdata\aegiswin")
        || path_is_within(rel, r"\programdata\winforge")
        || in_dynamic_sys
        || in_dynamic_pf
        || in_dynamic_pf86
        || in_dynamic_pd
    {
        return Err(ProtectedPathError::SacredPath(original_display.to_string()));
    }

    // Reject critical top-level OS roots & user container roots themselves
    if matches!(rel, r"\windows" | r"\users" | r"\programdata")
        || env_roots
            .exact_user_containers
            .iter()
            .any(|c| c == trimmed || path_is_within(c, trimmed))
    {
        return Err(ProtectedPathError::SacredPath(original_display.to_string()));
    }

    // Reject if inside OR an ancestor of known OS sacred user directories
    for sacred in known_sacred_roots() {
        if !sacred.is_empty() && (path_is_within(trimmed, sacred) || path_is_within(sacred, trimmed)) {
            return Err(ProtectedPathError::SacredPath(original_display.to_string()));
        }
    }

    let segments: Vec<&str> = trimmed.split('\\').filter(|s| !s.is_empty()).collect();

    // Reject `X:\Users\<user>`, `X:\Users\<user>\AppData`, and `X:\Users\<user>\AppData\{Local,Roaming,LocalLow}`
    if segments.len() >= 3 && segments[1] == "users" {
        if segments.len() == 3 {
            return Err(ProtectedPathError::SacredPath(original_display.to_string()));
        }
        if segments.len() == 4 && segments[3] == "appdata" {
            return Err(ProtectedPathError::SacredPath(original_display.to_string()));
        }
        if segments.len() == 5
            && segments[3] == "appdata"
            && matches!(segments[4], "local" | "roaming" | "locallow")
        {
            return Err(ProtectedPathError::SacredPath(original_display.to_string()));
        }
        // Check sacred user folder only at `X:\Users\<user>\<sacred>`, never on the username itself (`segments[2]`)
        // or unrelated cache subfolders nested inside `%TEMP%`.
        if SACRED_FOLDER_NAMES.contains(&segments[3]) {
            return Err(ProtectedPathError::SacredPath(original_display.to_string()));
        }
    }

    if segments.contains(&".ssh") {
        return Err(ProtectedPathError::SacredPath(original_display.to_string()));
    }

    if let Some(last) = segments.last() {
        if SENSITIVE_BROWSER_FILENAMES.contains(last) {
            return Err(ProtectedPathError::SensitiveBrowserData(
                original_display.to_string(),
            ));
        }
    }

    Ok(())
}

fn has_parent_traversal(path: &Path, raw_str: &str) -> bool {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return true;
    }
    raw_str
        .split(['\\', '/'])
        .any(|seg| seg.trim() == "..")
}

/// Validates a path before any scan cleanup or deletion:
/// rejects `..` traversal, control/NUL chars, relative paths, symlinks/junctions (reparse points),
/// sacred user dirs, System32/DriverStore/Prefetch/WinSxS, and sensitive browser session files.
pub fn validate_cleanup_path(path: &Path) -> Result<PathBuf, ProtectedPathError> {
    let raw_str = path.to_string_lossy();
    if raw_str.trim().is_empty() || raw_str.chars().any(|c| c == '\0' || c.is_control()) {
        return Err(ProtectedPathError::SacredPath(raw_str.to_string()));
    }
    if has_parent_traversal(path, &raw_str) {
        return Err(ProtectedPathError::Traversal(raw_str.to_string()));
    }

    if is_reparse_point(path) {
        return Err(ProtectedPathError::ReparsePoint(raw_str.to_string()));
    }

    let raw_norm = normalize_for_match(path);
    check_normalized(&raw_norm, &raw_str)?;

    if path.exists() {
        let canon = std::fs::canonicalize(path)
            .map_err(|_| ProtectedPathError::SacredPath(raw_str.to_string()))?;
        if is_reparse_point(&canon) {
            return Err(ProtectedPathError::ReparsePoint(canon.display().to_string()));
        }
        let canon_norm = normalize_for_match(&canon);
        check_normalized(&canon_norm, &canon.display().to_string())?;
        return Ok(canon);
    }

    Ok(path.to_path_buf())
}

/// Fast in-memory safety check for child entries under an already-canonicalized non-reparse root.
pub fn check_child_path_fast(path: &Path) -> Result<(), ProtectedPathError> {
    let raw_str = path.to_string_lossy();
    if raw_str.trim().is_empty() || raw_str.chars().any(|c| c == '\0' || c.is_control()) {
        return Err(ProtectedPathError::SacredPath(raw_str.to_string()));
    }
    if has_parent_traversal(path, &raw_str) {
        return Err(ProtectedPathError::Traversal(raw_str.to_string()));
    }
    let norm = normalize_for_match(path);
    check_normalized(&norm, &raw_str)
}

/// Checks both the immutable Windows AppX blacklist and dynamic Ryzen X3D Game Bar protection.
pub fn is_protected_appx(package_name: &str, ryzen_x3d_active: bool) -> bool {
    let lower = package_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if IMMUTABLE_APPX_BLACKLIST
        .iter()
        .any(|blocked| lower.contains(blocked))
    {
        return true;
    }
    ryzen_x3d_active && lower.contains("xboxgamingoverlay")
}
