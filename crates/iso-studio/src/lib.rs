#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use thiserror::Error;
use uuid::Uuid;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Safe offline AppX debloat list; WebView2 and Xbox Game Bar are strictly protected.
pub const SAFE_OFFLINE_APPX_PREFIXES: &[&str] = &[
    "Microsoft.BingNews",
    "Microsoft.BingWeather",
    "Microsoft.GetHelp",
    "Microsoft.Getstarted",
    "Microsoft.MicrosoftSolitaireCollection",
    "Microsoft.People",
    "Microsoft.WindowsFeedbackHub",
    "Microsoft.YourPhone",
    "Clipchamp.Clipchamp",
    "Microsoft.549981C3F5F10", // Cortana
];

#[derive(Debug, Error)]
pub enum IsoStudioError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Missing required tool: {0}")]
    MissingTool(String),
    #[error("Invalid ISO configuration: {0}")]
    InvalidConfig(String),
    #[error("Unsafe or invalid path: {0}")]
    UnsafePath(String),
    #[error("External command failed: {0}")]
    CommandFailed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsoTargetOs {
    Windows10,
    Windows11,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoToolStatus {
    pub dism_available: bool,
    pub oscdimg_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoVerifyResult {
    pub path: String,
    pub file_size_bytes: u64,
    pub sha256_hex: String,
    pub expected_sha256: Option<String>,
    pub matches_expected: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoBuildConfig {
    pub source_iso_path: String,
    pub output_iso_path: String,
    pub target_os: IsoTargetOs,
    pub edition_index: u32,
    pub locale: String,
    pub local_username: String,
    pub bypass_tpm_secureboot_ram: bool,
    pub bypass_ms_account: bool,
    pub privacy_oobe: bool,
    pub disable_windows_ai: bool,
    pub debloat_appx: bool,
    pub drivers_dir: Option<String>,
    pub custom_scripts_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoStepLog {
    pub step: String,
    pub command: String,
    pub success: bool,
    pub dry_run: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoBuildResult {
    pub dry_run: bool,
    pub success: bool,
    pub output_path: String,
    pub autounattend_xml: String,
    pub logs: Vec<IsoStepLog>,
}

fn find_in_path(exe: &str) -> Option<String> {
    let out = Command::new("where.exe")
        .arg(exe)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn detect_iso_tools() -> IsoToolStatus {
    let dism_available = find_in_path("dism.exe").is_some();
    let adk_candidates = [
        r"C:\Program Files (x86)\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe",
        r"C:\Program Files\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe",
    ];
    let oscdimg_path = find_in_path("oscdimg.exe").or_else(|| {
        adk_candidates
            .iter()
            .find(|p| Path::new(p).exists())
            .map(|s| (*s).to_string())
    });

    IsoToolStatus {
        dism_available,
        oscdimg_path,
    }
}

pub fn verify_iso_sha256(
    iso_path: &Path,
    expected_sha256: Option<&str>,
) -> Result<IsoVerifyResult, IsoStudioError> {
    if !iso_path.exists() {
        return Err(IsoStudioError::InvalidConfig(format!(
            "ISO file does not exist: {}",
            iso_path.display()
        )));
    }
    let meta = std::fs::metadata(iso_path)?;
    let file = File::open(iso_path)?;
    let mut reader = BufReader::with_capacity(1024 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    let digest = hasher.finalize();
    let mut sha256_hex = String::with_capacity(64);
    for b in digest {
        sha256_hex.push_str(&format!("{:02x}", b));
    }

    let cleaned_expected = expected_sha256
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let matches_expected = cleaned_expected.as_ref().map(|exp| exp == &sha256_hex);

    Ok(IsoVerifyResult {
        path: iso_path.display().to_string(),
        file_size_bytes: meta.len(),
        sha256_hex,
        expected_sha256: cleaned_expected,
        matches_expected,
    })
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Sanitizes Windows local OOBE username against SAM forbidden characters, 20-char limit, and reserved accounts.
pub fn sanitize_oobe_username(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '/' | '\\' | '[' | ']' | ':' | ';' | '|' | '=' | ',' | '+' | '*' | '?' | '<' | '>' | '"' | '@'
                )
        })
        .collect();
    let trimmed: String = cleaned.trim().trim_end_matches('.').chars().take(20).collect();
    let lower = trimmed.to_ascii_lowercase();
    let is_reserved = matches!(
        lower.as_str(),
        "" | "administrator"
            | "administrador"
            | "guest"
            | "invitado"
            | "defaultaccount"
            | "wdagutilityaccount"
            | "system"
    );
    if is_reserved {
        "WinUtilityDBUser".to_string()
    } else {
        trimmed
    }
}

fn validate_safe_output_path(path: &Path, expected_ext: &str) -> Result<(), IsoStudioError> {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| c == '\0' || c.is_control())
        || trimmed.contains("..")
    {
        return Err(IsoStudioError::UnsafePath(raw.to_string()));
    }
    let norm = trimmed.replace('/', "\\");
    let b = norm.as_bytes();
    let has_drive = b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    if !has_drive {
        return Err(IsoStudioError::UnsafePath(format!(
            "Expected absolute Windows drive path: {}",
            raw
        )));
    }
    let low = norm.to_ascii_lowercase();
    let rel = &low[2..];
    let sys_root_low = std::env::var("SystemRoot")
        .ok()
        .map(|s| s.trim().replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase());
    let in_sys_root = sys_root_low
        .as_deref()
        .is_some_and(|sr| low == sr || low.starts_with(&format!(r"{}\", sr)));

    if in_sys_root
        || rel.starts_with(r"\windows\")
        || rel == r"\windows"
        || rel.starts_with(r"\program files\")
        || rel == r"\program files"
        || rel.starts_with(r"\program files (x86)\")
        || rel == r"\program files (x86)"
    {
        return Err(IsoStudioError::UnsafePath(format!(
            "Writing to protected OS directory is forbidden: {}",
            raw
        )));
    }
    let ext_ok = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case(expected_ext))
        .unwrap_or(false);
    if !ext_ok {
        return Err(IsoStudioError::UnsafePath(format!(
            "Expected '.{}' file extension for '{}'",
            expected_ext, raw
        )));
    }
    Ok(())
}

pub fn generate_autounattend_xml(cfg: &IsoBuildConfig) -> String {
    let locale = escape_xml(if cfg.locale.trim().is_empty() {
        "es-ES"
    } else {
        cfg.locale.trim()
    });
    let safe_user = sanitize_oobe_username(&cfg.local_username);
    let username = escape_xml(&safe_user);

    let mut pe_cmds = Vec::new();
    if cfg.bypass_tpm_secureboot_ram {
        for (idx, name) in [
            "BypassTPMCheck",
            "BypassSecureBootCheck",
            "BypassRAMCheck",
            "BypassCPUCheck",
        ]
        .iter()
        .enumerate()
        {
            pe_cmds.push(format!(
                r#"        <RunSynchronousCommand wcm:action="add">
          <Order>{}</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v {} /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>"#,
                idx + 1,
                name
            ));
        }
    }

    let pe_block = if pe_cmds.is_empty() {
        String::new()
    } else {
        format!(
            "      <RunSynchronous>\n{}\n      </RunSynchronous>\n",
            pe_cmds.join("\n")
        )
    };

    let mut spec_cmds = Vec::new();
    let mut order = 1usize;
    if cfg.bypass_ms_account {
        spec_cmds.push(format!(
            r#"        <RunSynchronousCommand wcm:action="add">
          <Order>{}</Order>
          <Path>reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v BypassNRO /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>"#,
            order
        ));
        order += 1;
    }
    if cfg.privacy_oobe {
        for (path, val, data) in [
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", "0"),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableWindowsConsumerFeatures", "1"),
        ] {
            spec_cmds.push(format!(
                r#"        <RunSynchronousCommand wcm:action="add">
          <Order>{}</Order>
          <Path>reg add {} /v {} /t REG_DWORD /d {} /f</Path>
        </RunSynchronousCommand>"#,
                order, path, val, data
            ));
            order += 1;
        }
    }
    if cfg.disable_windows_ai {
        for (path, val) in [
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot"),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis"),
        ] {
            spec_cmds.push(format!(
                r#"        <RunSynchronousCommand wcm:action="add">
          <Order>{}</Order>
          <Path>reg add {} /v {} /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>"#,
                order, path, val
            ));
            order += 1;
        }
    }

    let spec_block = if spec_cmds.is_empty() {
        String::new()
    } else {
        format!(
            r#"  <settings pass="specialize">
    <component name="Microsoft-Windows-Deployment" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
      <RunSynchronous>
{}
      </RunSynchronous>
    </component>
  </settings>
"#,
            spec_cmds.join("\n")
        )
    };

    let hide_online = if cfg.bypass_ms_account { "true" } else { "false" };
    let os_comment = match cfg.target_os {
        IsoTargetOs::Windows10 => "Windows 10",
        IsoTargetOs::Windows11 => "Windows 11",
    };

    let first_logon_block = if cfg
        .custom_scripts_dir
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        r#"      <FirstLogonCommands>
        <SynchronousCommand wcm:action="add">
          <Order>1</Order>
          <CommandLine>cmd /c for %f in (C:\WinUtilityDBScripts\*.cmd C:\WinUtilityDBScripts\*.bat) do call "%f"</CommandLine>
          <Description>Run WinUtility DB post-install batch scripts</Description>
        </SynchronousCommand>
        <SynchronousCommand wcm:action="add">
          <Order>2</Order>
          <CommandLine>powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem 'C:\WinUtilityDBScripts\*.ps1' -ErrorAction SilentlyContinue | ForEach-Object { &amp; $_.FullName }"</CommandLine>
          <Description>Run WinUtility DB post-install PowerShell scripts</Description>
        </SynchronousCommand>
      </FirstLogonCommands>
"#
    } else {
        ""
    };

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!-- Generated by WinUtility DB ISO Studio ({os_comment}) -->
<unattend xmlns="urn:schemas-microsoft-com:unattend">
  <settings pass="windowsPE">
    <component name="Microsoft-Windows-International-Core-WinPE" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <SetupUILanguage>
        <UILanguage>{locale}</UILanguage>
      </SetupUILanguage>
      <InputLocale>{locale}</InputLocale>
      <SystemLocale>{locale}</SystemLocale>
      <UILanguage>{locale}</UILanguage>
      <UserLocale>{locale}</UserLocale>
    </component>
    <component name="Microsoft-Windows-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
{pe_block}      <UserData>
        <ProductKey>
          <Key></Key>
          <WillShowUI>OnError</WillShowUI>
        </ProductKey>
        <AcceptEula>true</AcceptEula>
      </UserData>
    </component>
  </settings>
{spec_block}  <settings pass="oobeSystem">
    <component name="Microsoft-Windows-International-Core" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <InputLocale>{locale}</InputLocale>
      <SystemLocale>{locale}</SystemLocale>
      <UILanguage>{locale}</UILanguage>
      <UserLocale>{locale}</UserLocale>
    </component>
    <component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
      <OOBE>
        <HideEULAPage>true</HideEULAPage>
        <HideOEMRegistrationScreen>true</HideOEMRegistrationScreen>
        <HideOnlineAccountScreens>{hide_online}</HideOnlineAccountScreens>
        <HideWirelessSetupInOOBE>{hide_online}</HideWirelessSetupInOOBE>
        <ProtectYourPC>3</ProtectYourPC>
      </OOBE>
      <UserAccounts>
        <LocalAccounts>
          <LocalAccount wcm:action="add">
            <Name>{username}</Name>
            <Group>Administrators</Group>
            <Password>
              <Value></Value>
              <PlainText>true</PlainText>
            </Password>
          </LocalAccount>
        </LocalAccounts>
      </UserAccounts>
{first_logon_block}    </component>
  </settings>
</unattend>
"#
    )
}

pub fn export_autounattend_file(
    cfg: &IsoBuildConfig,
    output_path: &Path,
) -> Result<String, IsoStudioError> {
    validate_safe_output_path(output_path, "xml")?;
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let xml = generate_autounattend_xml(cfg);
    std::fs::write(output_path, &xml)?;
    Ok(output_path.display().to_string())
}

struct TempWorkDirGuard(std::path::PathBuf);

impl Drop for TempWorkDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn validate_safe_input_path(raw: &str, label: &str) -> Result<(), IsoStudioError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| c == '\0' || c.is_control())
        || trimmed.contains("..")
    {
        return Err(IsoStudioError::InvalidConfig(format!(
            "{} path is invalid or contains unsafe characters",
            label
        )));
    }
    Ok(())
}

const ISO_MOUNT_AND_COPY_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$src = $env:WINUTILITY_ISO_SRC
$dst = $env:WINUTILITY_ISO_DST
$img = Mount-DiskImage -ImagePath $src -PassThru
try {
    $vol = $img | Get-Volume | Where-Object { $_.DriveLetter } | Select-Object -First 1
    if (-not $vol) { throw 'Mounted ISO drive letter not found' }
    $drv = "$($vol.DriveLetter):\"
    robocopy $drv $dst /E /NFL /NDL /NJH /NJS | Out-Null
    if ($LASTEXITCODE -gt 7) { throw "robocopy failed with exit code $LASTEXITCODE" }
    Get-ChildItem -LiteralPath $dst -Recurse -Force | ForEach-Object {
        $_.Attributes = $_.Attributes -band (-bnot [IO.FileAttributes]::ReadOnly)
    }
} finally {
    Dismount-DiskImage -ImagePath $src -ErrorAction SilentlyContinue | Out-Null
}
"#;

fn run_cmd_with_env(
    prog: &str,
    args: &[&str],
    envs: &[(&str, &std::ffi::OsStr)],
) -> Result<String, IsoStudioError> {
    let mut cmd = Command::new(prog);
    cmd.args(args).creation_flags(CREATE_NO_WINDOW);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let combined = format!("{} {}", stderr.trim(), stdout.trim());
        return Err(IsoStudioError::CommandFailed(format!(
            "{} {} -> {}",
            prog,
            args.join(" "),
            combined.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn run_cmd(prog: &str, args: &[&str]) -> Result<String, IsoStudioError> {
    run_cmd_with_env(prog, args, &[])
}

pub fn build_custom_iso(
    cfg: &IsoBuildConfig,
    dry_run: bool,
) -> Result<IsoBuildResult, IsoStudioError> {
    if cfg.edition_index == 0 {
        return Err(IsoStudioError::InvalidConfig(
            "Edition index must be at least 1".to_string(),
        ));
    }
    validate_safe_input_path(&cfg.source_iso_path, "Source ISO")?;
    validate_safe_output_path(Path::new(&cfg.output_iso_path), "iso")?;

    let src_norm = cfg.source_iso_path.trim().replace('/', "\\").to_ascii_lowercase();
    let dst_norm = cfg.output_iso_path.trim().replace('/', "\\").to_ascii_lowercase();
    if src_norm == dst_norm {
        return Err(IsoStudioError::InvalidConfig(
            "Output ISO path cannot be identical to source ISO path".to_string(),
        ));
    }
    if let Some(drv) = &cfg.drivers_dir {
        if !drv.trim().is_empty() {
            validate_safe_input_path(drv, "Drivers directory")?;
        }
    }
    if let Some(scripts) = &cfg.custom_scripts_dir {
        if !scripts.trim().is_empty() {
            validate_safe_input_path(scripts, "Custom scripts directory")?;
        }
    }

    let xml = generate_autounattend_xml(cfg);
    let tools = detect_iso_tools();
    let oscdimg_display = tools
        .oscdimg_path
        .clone()
        .unwrap_or_else(|| "oscdimg.exe (Windows ADK)".to_string());

    let mut logs = Vec::new();
    let prefix = if dry_run { "[DRY-RUN] " } else { "" };

    if dry_run {
        logs.push(IsoStepLog {
            step: "mount_iso".into(),
            command: format!("{}Mount-DiskImage -ImagePath '{}'", prefix, cfg.source_iso_path),
            success: true,
            dry_run: true,
            detail: "Would mount source ISO and copy contents to temporary build workspace".into(),
        });
        logs.push(IsoStepLog {
            step: "dism_mount".into(),
            command: format!(
                "{}dism /Mount-Image /ImageFile:install.wim /Index:{} /MountDir:mount",
                prefix, cfg.edition_index
            ),
            success: true,
            dry_run: true,
            detail: format!("Target OS: {:?}, Edition index: {}", cfg.target_os, cfg.edition_index),
        });
        if cfg.debloat_appx {
            logs.push(IsoStepLog {
                step: "offline_debloat".into(),
                command: format!(
                    "{}dism /Image:mount /Remove-ProvisionedAppxPackage (WebView2 & GameBar protected)",
                    prefix
                ),
                success: true,
                dry_run: true,
                detail: format!("{} safe AppX prefixes queued", SAFE_OFFLINE_APPX_PREFIXES.len()),
            });
        }
        if let Some(drv) = &cfg.drivers_dir {
            if !drv.trim().is_empty() {
                logs.push(IsoStepLog {
                    step: "inject_drivers".into(),
                    command: format!("{}dism /Image:mount /Add-Driver /Driver:'{}' /Recurse", prefix, drv),
                    success: true,
                    dry_run: true,
                    detail: "Would inject storage/network INF drivers".into(),
                });
            }
        }
        logs.push(IsoStepLog {
            step: "inject_autounattend".into(),
            command: format!("{}WRITE autounattend.xml ({} bytes)", prefix, xml.len()),
            success: true,
            dry_run: true,
            detail: "Injects autounattend.xml into ISO root and \\$OEM$\\$$\\Panther".into(),
        });
        logs.push(IsoStepLog {
            step: "dism_commit".into(),
            command: format!("{}dism /Unmount-Image /MountDir:mount /Commit", prefix),
            success: true,
            dry_run: true,
            detail: "Commits WIM image modifications".into(),
        });
        logs.push(IsoStepLog {
            step: "pack_iso".into(),
            command: format!("{}'{}' -m -o -u2 -udfver102 ... '{}'", prefix, oscdimg_display, cfg.output_iso_path),
            success: true,
            dry_run: true,
            detail: "Builds bootable BIOS/UEFI Windows ISO".into(),
        });

        return Ok(IsoBuildResult {
            dry_run: true,
            success: true,
            output_path: cfg.output_iso_path.clone(),
            autounattend_xml: xml,
            logs,
        });
    }

    // Live execution requires source ISO, dism.exe, and oscdimg.exe
    let src_path = Path::new(&cfg.source_iso_path);
    if !src_path.exists() {
        return Err(IsoStudioError::InvalidConfig(format!(
            "Source ISO does not exist: {}",
            cfg.source_iso_path
        )));
    }
    if !tools.dism_available {
        return Err(IsoStudioError::MissingTool("dism.exe".to_string()));
    }
    let oscdimg = tools.oscdimg_path.ok_or_else(|| {
        IsoStudioError::MissingTool(
            "oscdimg.exe (install Windows ADK Deployment Tools or export autounattend.xml for Rufus)"
                .to_string(),
        )
    })?;

    let out_path = Path::new(&cfg.output_iso_path);
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let work_dir = std::env::temp_dir().join(format!("winutility_db_iso_{}", Uuid::new_v4()));
    let iso_root = work_dir.join("iso");
    let mount_dir = work_dir.join("mount");
    std::fs::create_dir_all(&iso_root)?;
    let _work_guard = TempWorkDirGuard(work_dir.clone());
    std::fs::create_dir_all(&mount_dir)?;

    run_cmd_with_env(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", ISO_MOUNT_AND_COPY_SCRIPT],
        &[
            ("WINUTILITY_ISO_SRC", std::ffi::OsStr::new(&cfg.source_iso_path)),
            ("WINUTILITY_ISO_DST", iso_root.as_os_str()),
        ],
    )?;
    logs.push(IsoStepLog {
        step: "mount_iso".into(),
        command: "Mount-DiskImage + robocopy + attrib -R".into(),
        success: true,
        dry_run: false,
        detail: "Copied ISO payload and cleared ReadOnly attributes".into(),
    });

    // Write autounattend.xml to ISO root and $OEM$\$$\Panther
    std::fs::write(iso_root.join("autounattend.xml"), &xml)?;
    let panther_dir = iso_root.join("sources").join("$OEM$").join("$$").join("Panther");
    std::fs::create_dir_all(&panther_dir)?;
    std::fs::write(panther_dir.join("unattend.xml"), &xml)?;
    logs.push(IsoStepLog {
        step: "inject_autounattend".into(),
        command: "WRITE autounattend.xml".into(),
        success: true,
        dry_run: false,
        detail: "Wrote autounattend.xml into ISO root and \\$OEM$\\$$\\Panther".into(),
    });

    let wim_path = iso_root.join("sources").join("install.wim");
    let esd_path = iso_root.join("sources").join("install.esd");
    let has_drivers = cfg
        .drivers_dir
        .as_deref()
        .is_some_and(|d| !d.trim().is_empty() && Path::new(d).exists());
    let needs_wim_edit = cfg.debloat_appx || has_drivers;

    let exported_from_esd = needs_wim_edit && !wim_path.exists() && esd_path.exists();
    if exported_from_esd {
        let src_arg = format!("/SourceImageFile:{}", esd_path.display());
        let idx_arg = format!("/SourceIndex:{}", cfg.edition_index);
        let dst_arg = format!("/DestinationImageFile:{}", wim_path.display());
        run_cmd(
            "dism.exe",
            &[
                "/English",
                "/Export-Image",
                &src_arg,
                &idx_arg,
                &dst_arg,
                "/Compress:max",
                "/CheckIntegrity",
            ],
        )?;
        let _ = std::fs::remove_file(&esd_path);
        logs.push(IsoStepLog {
            step: "convert_esd".into(),
            command: "dism /Export-Image install.esd -> install.wim".into(),
            success: true,
            dry_run: false,
            detail: format!("Exported edition index {} from install.esd to editable install.wim", cfg.edition_index),
        });
    }

    let mount_arg = format!("/MountDir:{}", mount_dir.display());
    if needs_wim_edit && wim_path.exists() {
        let img_arg = format!("/ImageFile:{}", wim_path.display());
        let idx_arg = format!("/Index:{}", if exported_from_esd { 1 } else { cfg.edition_index });
        run_cmd(
            "dism.exe",
            &["/English", "/Mount-Image", &img_arg, &idx_arg, &mount_arg],
        )?;

        if cfg.debloat_appx {
            let img_mount = format!("/Image:{}", mount_dir.display());
            if let Ok(pkgs_out) =
                run_cmd("dism.exe", &["/English", &img_mount, "/Get-ProvisionedAppxPackages"])
            {
                let mut removed = 0usize;
                for line in pkgs_out.lines() {
                    let trimmed = line.trim();
                    if let Some((_, pkg_name)) = trimmed.split_once("PackageName :") {
                        let pkg = pkg_name.trim();
                        let lower = pkg.to_ascii_lowercase();
                        if lower.contains("webview2") || lower.contains("xboxgamingoverlay") {
                            continue;
                        }
                        if SAFE_OFFLINE_APPX_PREFIXES.iter().any(|pref| pkg.starts_with(pref)) {
                            let pkg_arg = format!("/PackageName:{}", pkg);
                            if run_cmd(
                                "dism.exe",
                                &["/English", &img_mount, "/Remove-ProvisionedAppxPackage", &pkg_arg],
                            )
                            .is_ok()
                            {
                                removed += 1;
                            }
                        }
                    }
                }
                logs.push(IsoStepLog {
                    step: "offline_debloat".into(),
                    command: "dism /Remove-ProvisionedAppxPackage".into(),
                    success: true,
                    dry_run: false,
                    detail: format!("Removed {} safe provisioned AppX packages (WebView2 & GameBar preserved)", removed),
                });
            }
        }

        if let Some(drv) = &cfg.drivers_dir {
            if !drv.trim().is_empty() && Path::new(drv).exists() {
                let img_mount = format!("/Image:{}", mount_dir.display());
                let drv_arg = format!("/Driver:{}", drv);
                match run_cmd("dism.exe", &["/English", &img_mount, "/Add-Driver", &drv_arg, "/Recurse"]) {
                    Ok(_) => logs.push(IsoStepLog {
                        step: "inject_drivers".into(),
                        command: format!("dism /Add-Driver /Driver:{}", drv),
                        success: true,
                        dry_run: false,
                        detail: "Injected INF drivers into offline image".into(),
                    }),
                    Err(e) => logs.push(IsoStepLog {
                        step: "inject_drivers".into(),
                        command: format!("dism /Add-Driver /Driver:{}", drv),
                        success: false,
                        dry_run: false,
                        detail: e.to_string(),
                    }),
                }
            }
        }

        if let Err(e) = run_cmd("dism.exe", &["/English", "/Unmount-Image", &mount_arg, "/Commit"]) {
            let _ = run_cmd("dism.exe", &["/English", "/Unmount-Image", &mount_arg, "/Discard"]);
            return Err(e);
        }
        logs.push(IsoStepLog {
            step: "dism_commit".into(),
            command: "dism /Unmount-Image /Commit".into(),
            success: true,
            dry_run: false,
            detail: "Updated install.wim".into(),
        });
    }

    if let Some(scripts) = &cfg.custom_scripts_dir {
        if !scripts.trim().is_empty() && Path::new(scripts).exists() {
            let oem_dir = iso_root.join("sources").join("$OEM$").join("$1").join("WinUtilityDBScripts");
            std::fs::create_dir_all(&oem_dir)?;
            for entry in std::fs::read_dir(scripts)?.flatten() {
                if entry.path().is_file() {
                    let _ = std::fs::copy(entry.path(), oem_dir.join(entry.file_name()));
                }
            }
        }
    }

    // Run oscdimg with CWD = iso_root so `-bootdata` never breaks on spaces in %TEMP%
    let boot_data = r"-bootdata:2#p0,e,bboot\etfsboot.com#pEF,e,befi\microsoft\boot\efisys.bin";
    let oscdimg_out = Command::new(&oscdimg)
        .current_dir(&iso_root)
        .args(["-m", "-o", "-u2", "-udfver102", boot_data, ".", &cfg.output_iso_path])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !oscdimg_out.status.success() {
        return Err(IsoStudioError::CommandFailed(format!(
            "{} -> {} {}",
            oscdimg,
            String::from_utf8_lossy(&oscdimg_out.stderr).trim(),
            String::from_utf8_lossy(&oscdimg_out.stdout).trim()
        )));
    }

    logs.push(IsoStepLog {
        step: "pack_iso".into(),
        command: format!("oscdimg -> {}", cfg.output_iso_path),
        success: true,
        dry_run: false,
        detail: "Generated custom bootable ISO".into(),
    });

    Ok(IsoBuildResult {
        dry_run: false,
        success: true,
        output_path: cfg.output_iso_path.clone(),
        autounattend_xml: xml,
        logs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cfg() -> IsoBuildConfig {
        IsoBuildConfig {
            source_iso_path: r"C:\ISOs\Win11_24H2.iso".into(),
            output_iso_path: r"C:\ISOs\Win11_WinUtilityDB.iso".into(),
            target_os: IsoTargetOs::Windows11,
            edition_index: 1,
            locale: "es-ES".into(),
            local_username: "Admin&Test".into(),
            bypass_tpm_secureboot_ram: true,
            bypass_ms_account: true,
            privacy_oobe: true,
            disable_windows_ai: true,
            debloat_appx: true,
            drivers_dir: Some(r"C:\Drivers".into()),
            custom_scripts_dir: None,
        }
    }

    #[test]
    fn autounattend_generation_win11_and_xml_escaping() {
        let cfg = sample_cfg();
        let xml = generate_autounattend_xml(&cfg);
        assert!(xml.contains("BypassTPMCheck"));
        assert!(xml.contains("BypassNRO"));
        assert!(xml.contains("TurnOffWindowsCopilot"));
        assert!(xml.contains("DisableAIDataAnalysis"));
        assert!(xml.contains("<Name>Admin&amp;Test</Name>"));
        assert!(!xml.contains("Admin&Test"));

        assert_eq!(sanitize_oobe_username("Administrator"), "WinUtilityDBUser");
        assert_eq!(sanitize_oobe_username("Guest"), "WinUtilityDBUser");
        assert_eq!(sanitize_oobe_username("VeryLongUsername1234567890"), "VeryLongUsername1234");
        assert_eq!(sanitize_oobe_username("User:/\\*<>@Name"), "UserName");

        let joined = SAFE_OFFLINE_APPX_PREFIXES.join(",").to_ascii_lowercase();
        assert!(!joined.contains("webview2"));
        assert!(!joined.contains("xboxgamingoverlay"));

        assert!(export_autounattend_file(&cfg, Path::new(r"C:\Windows\System32\bad.xml")).is_err());
        assert!(export_autounattend_file(&cfg, Path::new(r"C:\ISOs\not_xml.txt")).is_err());
    }

    #[test]
    fn verify_iso_sha256_streaming_check() {
        let tmp = std::env::temp_dir().join(format!("winutility_db_iso_test_{}.bin", Uuid::new_v4()));
        let payload = b"winutility-db-iso-payload";
        std::fs::write(&tmp, payload).unwrap();

        let res = verify_iso_sha256(&tmp, None).unwrap();
        assert_eq!(res.file_size_bytes, payload.len() as u64);
        assert_eq!(res.sha256_hex.len(), 64);
        assert_eq!(res.matches_expected, None);

        let ok_res = verify_iso_sha256(&tmp, Some(&res.sha256_hex.to_ascii_uppercase())).unwrap();
        assert_eq!(ok_res.matches_expected, Some(true));

        let bad_res = verify_iso_sha256(&tmp, Some("000000")).unwrap();
        assert_eq!(bad_res.matches_expected, Some(false));

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn build_custom_iso_dry_run_never_touches_disk() {
        let cfg = sample_cfg();
        let res = build_custom_iso(&cfg, true).unwrap();
        assert!(res.dry_run);
        assert!(res.success);
        assert!(res.logs.iter().any(|l| l.step == "dism_mount" && l.command.contains("[DRY-RUN]")));
        assert!(res.logs.iter().any(|l| l.step == "inject_drivers"));
        assert!(!Path::new(&cfg.output_iso_path).exists());

        let mut same = sample_cfg();
        same.output_iso_path = same.source_iso_path.clone();
        assert!(build_custom_iso(&same, true).is_err());

        // Verify mount/copy script never interpolates user paths directly
        assert!(ISO_MOUNT_AND_COPY_SCRIPT.contains("$env:WINUTILITY_ISO_SRC"));
        assert!(ISO_MOUNT_AND_COPY_SCRIPT.contains("$env:WINUTILITY_ISO_DST"));
        assert!(ISO_MOUNT_AND_COPY_SCRIPT.contains("-LiteralPath"));

        let mut unicode_iso = sample_cfg();
        unicode_iso.source_iso_path = "C:\\ISOs\\Win11\u{2019}; calc; #.iso".into();
        let unicode_dry = build_custom_iso(&unicode_iso, true).unwrap();
        assert!(unicode_dry.success);
    }

    #[test]
    fn ola2_iso_studio_path_key_and_edition_regressions() {
        let mut win11_dir_cfg = sample_cfg();
        win11_dir_cfg.output_iso_path = r"C:\Windows11\WinUtility_Out.iso".into();
        assert!(build_custom_iso(&win11_dir_cfg, true).is_ok());

        let mut sys_dir_cfg = sample_cfg();
        sys_dir_cfg.output_iso_path = r"C:\Windows\WinUtility_Out.iso".into();
        assert!(build_custom_iso(&sys_dir_cfg, true).is_err());

        let mut bad_ed = sample_cfg();
        bad_ed.edition_index = 0;
        assert!(build_custom_iso(&bad_ed, true).is_err());

        let xml = generate_autounattend_xml(&sample_cfg());
        assert!(xml.contains("<WillShowUI>OnError</WillShowUI>"));
    }
}
