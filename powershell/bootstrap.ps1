<#
.SYNOPSIS
    WinUtility DB Launcher (bootstrap.ps1) - Compatible with Windows PowerShell 5.1+
    1) Portable Mode: Downloads portable Rust binary from GitHub Releases, verifies SHA-256, runs and cleans temp binary.
    2) -Install Mode: Installs WinUtility DB to Program Files, adds Start Menu / Windows Search shortcut, and launches it.
    3) -NoBinary Mode: Runs pure PowerShell bilingual TUI reading the exact same manifests/*.json.
#>
[CmdletBinding()]
param(
    [switch]$Install,
    [switch]$Uninstall,
    [switch]$NoBinary,
    [switch]$DryRun,
    [string]$Repo = "Demian1621/WinUtility-DB",
    [string]$Version = "latest",
    [ValidateSet("", "es", "en")]
    [string]$Lang = ""
)

$ErrorActionPreference = "Stop"

# Ensure TLS 1.2+ on Windows PowerShell 5.1 before any HTTPS call
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch { $null = $_ }

if ($Repo -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') {
    throw "Invalid repository slug '$Repo'. Expected format 'owner/repo'."
}
if ($Version -notmatch '^[A-Za-z0-9_.-]+$') {
    throw "Invalid release version tag '$Version'."
}

function Get-DefaultLang {
    param([string]$Requested)
    if ($Requested -eq "es" -or $Requested -eq "en") {
        return $Requested
    }
    try {
        $culture = (Get-Culture).TwoLetterISOLanguageName.ToLowerInvariant()
        if ($culture -eq "es") { return "es" }
    } catch { $null = $_ }
    return "en"
}

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Assert-DownloadedSha256 {
    param([string]$SumsFile, [string]$FilePath, [string]$AssetName)
    $expectedLine = Get-Content -Path $SumsFile | Where-Object { $_ -match ("\s+" + [regex]::Escape($AssetName) + "$") } | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($expectedLine)) {
        throw "SHA256SUMS.txt does not contain an entry for $AssetName"
    }
    $expectedHash = ($expectedLine.Trim() -split "\s+")[0].ToLowerInvariant()
    if ($expectedHash -notmatch '^[0-9a-f]{64}$') {
        throw "Invalid SHA-256 format in SHA256SUMS.txt for $AssetName"
    }
    $actualHash = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($expectedHash -ne $actualHash) {
        throw "SHA-256 mismatch for $AssetName! Expected: $expectedHash | Actual: $actualHash"
    }
    return $actualHash
}

$uiLang = Get-DefaultLang -Requested $Lang
$scriptDir = $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($scriptDir)) {
    $scriptDir = (Get-Location).Path
}

$releaseBase = if ($Version -eq "latest") {
    "https://github.com/$Repo/releases/latest/download"
} else {
    "https://github.com/$Repo/releases/download/$Version"
}

if ((-not $DryRun) -and (-not (Test-IsAdmin))) {
    if ($uiLang -eq "es") {
        Write-Host "[WinUtility DB] Solicitando elevacion de Administrador..." -ForegroundColor Cyan
    } else {
        Write-Host "[WinUtility DB] Requesting Administrator privileges..." -ForegroundColor Cyan
    }

    $scriptPath = $PSCommandPath
    $elevTemp = $null
    if ([string]::IsNullOrWhiteSpace($scriptPath)) {
        $elevTemp = Join-Path $env:TEMP ("WinUtilityDB_Elev_" + [Guid]::NewGuid().ToString("N").Substring(0, 8))
        New-Item -ItemType Directory -Path $elevTemp -Force | Out-Null
        $sumsPath = Join-Path $elevTemp "SHA256SUMS.txt"
        $scriptPath = Join-Path $elevTemp "bootstrap.ps1"
        Invoke-WebRequest -Uri "$releaseBase/SHA256SUMS.txt" -OutFile $sumsPath -UseBasicParsing
        Invoke-WebRequest -Uri "$releaseBase/bootstrap.ps1" -OutFile $scriptPath -UseBasicParsing
        $null = Assert-DownloadedSha256 -SumsFile $sumsPath -FilePath $scriptPath -AssetName "bootstrap.ps1"
    }

    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$scriptPath`"")
    if ($Install) { $argList += "-Install" }
    if ($Uninstall) { $argList += "-Uninstall" }
    if ($NoBinary) { $argList += "-NoBinary" }
    if ($DryRun) { $argList += "-DryRun" }
    if (-not [string]::IsNullOrWhiteSpace($Repo)) { $argList += @("-Repo", "`"$Repo`"") }
    if (-not [string]::IsNullOrWhiteSpace($Version)) { $argList += @("-Version", "`"$Version`"") }
    if (-not [string]::IsNullOrWhiteSpace($Lang)) { $argList += @("-Lang", "`"$Lang`"") }

    try {
        Start-Process -FilePath "powershell.exe" -ArgumentList ($argList -join " ") -Verb RunAs -Wait
    } finally {
        if (($elevTemp) -and (Test-Path $elevTemp)) {
            Remove-Item -Path $elevTemp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
    exit 0
}

function Remove-WinUtilityDbInstallation {
    param([switch]$IsDryRun)
    $dirs = @(
        (Join-Path $env:ProgramFiles "WinUtility DB"),
        (Join-Path $env:LOCALAPPDATA "Programs\WinUtility DB")
    )
    $shortcuts = @(
        (Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\WinUtility DB.lnk"),
        (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\WinUtility DB.lnk")
    )
    $regKeys = @(
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinUtilityDB",
        "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinUtilityDB"
    )
    if ($IsDryRun) {
        Write-Host "[DRY-RUN] Would remove WinUtility DB install directories, Start Menu shortcuts, and Uninstall registry entry" -ForegroundColor Yellow
        return
    }
    foreach ($sc in $shortcuts) {
        if (Test-Path $sc) { Remove-Item -Path $sc -Force -ErrorAction SilentlyContinue }
    }
    foreach ($d in $dirs) {
        if (Test-Path $d) { Remove-Item -Path $d -Recurse -Force -ErrorAction SilentlyContinue }
    }
    foreach ($rk in $regKeys) {
        if (Test-Path $rk) { Remove-Item -Path $rk -Recurse -Force -ErrorAction SilentlyContinue }
    }
    if ($uiLang -eq "es") {
        Write-Host "[OK] WinUtility DB desinstalado del sistema y del Menu Inicio." -ForegroundColor Green
    } else {
        Write-Host "[OK] WinUtility DB uninstalled from system and Start Menu." -ForegroundColor Green
    }
}

function Install-WinUtilityDbBinary {
    param([string]$SourceExePath, [switch]$IsDryRun)
    $installDir = Join-Path $env:ProgramFiles "WinUtility DB"
    $targetExe = Join-Path $installDir "winutility-db.exe"
    $startMenuLink = Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\WinUtility DB.lnk"
    $uninstallReg = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinUtilityDB"

    if ($IsDryRun) {
        Write-Host "[DRY-RUN] Would install binary to $targetExe and create Start Menu shortcut $startMenuLink" -ForegroundColor Yellow
        return $targetExe
    }

    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    Copy-Item -Path $SourceExePath -Destination $targetExe -Force

    $wsh = New-Object -ComObject WScript.Shell
    $sc = $wsh.CreateShortcut($startMenuLink)
    $sc.TargetPath = $targetExe
    $sc.WorkingDirectory = $installDir
    $sc.IconLocation = "$targetExe,0"
    $sc.Description = "WinUtility DB - Windows 10/11 Precision Optimizer"
    $sc.Save()

    $displayVer = $null
    try {
        $fv = (Get-Item -LiteralPath $targetExe -ErrorAction SilentlyContinue).VersionInfo.FileVersion
        if (-not [string]::IsNullOrWhiteSpace($fv)) { $displayVer = $fv.Trim() }
    } catch { $null = $_ }
    if ([string]::IsNullOrWhiteSpace($displayVer)) {
        $displayVer = if ($Version -ne "latest") { $Version.TrimStart("v") } else { "0.1.1" }
    }

    $uninstallScript = Join-Path $installDir "uninstall.ps1"
    $uninstallBody = @"
`$ErrorActionPreference = "SilentlyContinue"
`$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
`$principal = New-Object Security.Principal.WindowsPrincipal(`$identity)
if (-not `$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Start-Process -FilePath "powershell.exe" -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File ```"`$PSCommandPath```"" -Verb RunAs
    exit 0
}
Remove-Item -LiteralPath '$startMenuLink' -Force -ErrorAction SilentlyContinue
Remove-Item -Path '$uninstallReg' -Recurse -Force -ErrorAction SilentlyContinue
Start-Process -FilePath "cmd.exe" -ArgumentList '/c timeout /t 2 /nobreak >nul & rmdir /s /q "$installDir"' -WindowStyle Hidden
"@
    [IO.File]::WriteAllText($uninstallScript, $uninstallBody, (New-Object System.Text.UTF8Encoding($false)))

    New-Item -Path $uninstallReg -Force | Out-Null
    Set-ItemProperty -Path $uninstallReg -Name "DisplayName" -Value "WinUtility DB"
    Set-ItemProperty -Path $uninstallReg -Name "DisplayVersion" -Value $displayVer
    Set-ItemProperty -Path $uninstallReg -Name "Publisher" -Value "WinUtility DB Contributors"
    Set-ItemProperty -Path $uninstallReg -Name "DisplayIcon" -Value $targetExe
    Set-ItemProperty -Path $uninstallReg -Name "InstallLocation" -Value $installDir
    Set-ItemProperty -Path $uninstallReg -Name "NoModify" -Value 1 -Type DWord
    Set-ItemProperty -Path $uninstallReg -Name "NoRepair" -Value 1 -Type DWord
    $uninstCmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallScript`""
    Set-ItemProperty -Path $uninstallReg -Name "UninstallString" -Value $uninstCmd

    if ($uiLang -eq "es") {
        Write-Host "[OK] Instalado en $targetExe y registrado en el Menu Inicio (ya aparece en la busqueda de Windows)." -ForegroundColor Green
    } else {
        Write-Host "[OK] Installed to $targetExe and registered in Start Menu (indexed by Windows Search)." -ForegroundColor Green
    }
    return $targetExe
}

if ($Uninstall) {
    Remove-WinUtilityDbInstallation -IsDryRun:$DryRun
    exit 0
}

if ((-not $NoBinary) -and (-not $Install) -and (-not $DryRun)) {
    Write-Host ""
    if ($uiLang -eq "es") {
        Write-Host "=== WinUtility DB Lanzador ===" -ForegroundColor Cyan
        Write-Host "1) Ejecutar ahora (Binario portable Rust + verificacion SHA-256)"
        Write-Host "2) Instalar en Windows (Program Files + acceso en Menu Inicio / Busqueda)"
        Write-Host "3) Modo Puro PowerShell TUI (-NoBinary, sin descargar .exe)"
        $choice = Read-Host "Elegi una opcion [1/2/3] (Enter = 1)"
    } else {
        Write-Host "=== WinUtility DB Launcher ===" -ForegroundColor Cyan
        Write-Host "1) Run now (Portable Rust binary + SHA-256 verification)"
        Write-Host "2) Install to Windows (Program Files + Start Menu / Windows Search shortcut)"
        Write-Host "3) Pure PowerShell TUI Mode (-NoBinary, zero .exe download)"
        $choice = Read-Host "Choose an option [1/2/3] (Enter = 1)"
    }
    if ($choice -eq "2") {
        $Install = $true
    } elseif ($choice -eq "3") {
        $NoBinary = $true
    }
}

if ($NoBinary) {
    $localFallback = Join-Path $scriptDir "fallback-tui.ps1"
    if (Test-Path $localFallback) {
        $params = @{ Lang = $uiLang }
        if ($DryRun) {
            $params["DryRun"] = $true
            $params["NonInteractive"] = $true
        }
        & $localFallback @params
        exit $LASTEXITCODE
    }

    if ($DryRun) {
        Write-Host "[DRY-RUN] Would download fallback-tui.ps1 and signed manifests from $releaseBase and verify against SHA256SUMS.txt" -ForegroundColor Yellow
        exit 0
    }

    $tuiName = "fallback-tui.ps1"
    $sumsName = "SHA256SUMS.txt"
    $tempDir = Join-Path $env:TEMP ("WinUtilityDB_TUI_" + [Guid]::NewGuid().ToString("N").Substring(0, 8))
    New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
    $tempPs = Join-Path $tempDir $tuiName
    $sumsPath = Join-Path $tempDir $sumsName

    try {
        Invoke-WebRequest -Uri "$releaseBase/$sumsName" -OutFile $sumsPath -UseBasicParsing
        Invoke-WebRequest -Uri "$releaseBase/$tuiName" -OutFile $tempPs -UseBasicParsing
        $verified = Assert-DownloadedSha256 -SumsFile $sumsPath -FilePath $tempPs -AssetName $tuiName
        Write-Host "[OK] fallback-tui.ps1 SHA-256 verified: $verified" -ForegroundColor Green

        $manifestTemp = Join-Path $tempDir "manifests"
        $localesTemp = Join-Path $manifestTemp "locales"
        New-Item -ItemType Directory -Path $localesTemp -Force | Out-Null

        $manifestAssets = @(
            @{ Asset = "tweaks.json"; Dest = (Join-Path $manifestTemp "tweaks.json") },
            @{ Asset = "profiles.json"; Dest = (Join-Path $manifestTemp "profiles.json") },
            @{ Asset = "locale-es.json"; Dest = (Join-Path $localesTemp "es.json") },
            @{ Asset = "locale-en.json"; Dest = (Join-Path $localesTemp "en.json") }
        )
        foreach ($ma in $manifestAssets) {
            Invoke-WebRequest -Uri "$releaseBase/$($ma.Asset)" -OutFile $ma.Dest -UseBasicParsing
            $null = Assert-DownloadedSha256 -SumsFile $sumsPath -FilePath $ma.Dest -AssetName $ma.Asset
        }
        Write-Host "[OK] Manifests & locales SHA-256 verified." -ForegroundColor Green

        $params = @{ Lang = $uiLang; ManifestDir = $manifestTemp }
        & $tempPs @params
    } finally {
        if (Test-Path $tempDir) { Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue }
    }
    exit 0
}

# Standard Portable Rust Binary Mode
$exeName = "winutility-db-x86_64-windows.exe"
$sumsName = "SHA256SUMS.txt"
$tempDir = Join-Path $env:TEMP ("WinUtilityDB_" + [Guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null

$exePath = Join-Path $tempDir $exeName
$sumsPath = Join-Path $tempDir $sumsName

try {
    if ($DryRun) {
        Write-Host "[DRY-RUN] Would download $releaseBase/$exeName and verify against $sumsName" -ForegroundColor Yellow
        if ($Install) {
            $null = Install-WinUtilityDbBinary -SourceExePath $exePath -IsDryRun
        }
        exit 0
    }

    if ($uiLang -eq "es") {
        Write-Host "[WinUtility DB] Descargando binario portable y checksums SHA-256..." -ForegroundColor Cyan
    } else {
        Write-Host "[WinUtility DB] Downloading portable binary and SHA-256 checksums..." -ForegroundColor Cyan
    }

    Invoke-WebRequest -Uri "$releaseBase/$sumsName" -OutFile $sumsPath -UseBasicParsing
    Invoke-WebRequest -Uri "$releaseBase/$exeName" -OutFile $exePath -UseBasicParsing
    $actualHash = Assert-DownloadedSha256 -SumsFile $sumsPath -FilePath $exePath -AssetName $exeName

    Write-Host "[OK] SHA-256 verified: $actualHash" -ForegroundColor Green
    if ($Install) {
        $installedExe = Install-WinUtilityDbBinary -SourceExePath $exePath
        Start-Process -FilePath $installedExe
        exit 0
    }
    $proc = Start-Process -FilePath $exePath -Wait -PassThru
    exit $proc.ExitCode
} finally {
    if (Test-Path $tempDir) {
        Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
