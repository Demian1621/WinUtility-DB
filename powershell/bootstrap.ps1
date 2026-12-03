<#
.SYNOPSIS
    WinUtility DB Dual Launcher (bootstrap.ps1) - Compatible with Windows PowerShell 5.1+
    1) Standard Mode: Downloads portable Rust binary from GitHub Releases, verifies SHA-256, runs & cleans temp binary.
    2) -NoBinary Mode: Runs pure PowerShell bilingual TUI reading the exact same manifests/*.json.
#>
[CmdletBinding()]
param(
    [switch]$NoBinary,
    [switch]$DryRun,
    [string]$Repo = "Demian1621/WinUtility-DB",
    [string]$Version = "latest",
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

if (-not $DryRun -and -not (Test-IsAdmin)) {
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
    if ($NoBinary) { $argList += "-NoBinary" }
    if ($DryRun) { $argList += "-DryRun" }
    if (-not [string]::IsNullOrWhiteSpace($Repo)) { $argList += @("-Repo", "`"$Repo`"") }
    if (-not [string]::IsNullOrWhiteSpace($Version)) { $argList += @("-Version", "`"$Version`"") }
    if (-not [string]::IsNullOrWhiteSpace($Lang)) { $argList += @("-Lang", "`"$Lang`"") }

    try {
        Start-Process -FilePath "powershell.exe" -ArgumentList ($argList -join " ") -Verb RunAs -Wait
    } finally {
        if ($elevTemp -and (Test-Path $elevTemp)) {
            Remove-Item -Path $elevTemp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
    exit 0
}

if (-not $NoBinary -and -not $DryRun) {
    Write-Host ""
    if ($uiLang -eq "es") {
        Write-Host "=== WinUtility DB Lanzador Dual ===" -ForegroundColor Cyan
        Write-Host "1) Modo Estandar (Binario portable Rust + verificacion SHA-256)"
        Write-Host "2) Modo Puro PowerShell TUI (-NoBinary, sin descargar .exe)"
        $choice = Read-Host "Elegi una opcion [1/2] (Enter = 1)"
    } else {
        Write-Host "=== WinUtility DB Dual Launcher ===" -ForegroundColor Cyan
        Write-Host "1) Standard Mode (Portable Rust binary + SHA-256 verification)"
        Write-Host "2) Pure PowerShell TUI Mode (-NoBinary, zero .exe download)"
        $choice = Read-Host "Choose an option [1/2] (Enter = 1)"
    }
    if ($choice -eq "2") {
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
        Write-Host "[DRY-RUN] Would download fallback-tui.ps1 from $releaseBase and verify against SHA256SUMS.txt" -ForegroundColor Yellow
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
        $rawRef = if ($Version -eq "latest") { "main" } else { $Version }
        $rawManifestBase = "https://raw.githubusercontent.com/$Repo/$rawRef/manifests"
        Invoke-WebRequest -Uri "$rawManifestBase/tweaks.json" -OutFile (Join-Path $manifestTemp "tweaks.json") -UseBasicParsing
        Invoke-WebRequest -Uri "$rawManifestBase/profiles.json" -OutFile (Join-Path $manifestTemp "profiles.json") -UseBasicParsing
        Invoke-WebRequest -Uri "$rawManifestBase/locales/es.json" -OutFile (Join-Path $localesTemp "es.json") -UseBasicParsing
        Invoke-WebRequest -Uri "$rawManifestBase/locales/en.json" -OutFile (Join-Path $localesTemp "en.json") -UseBasicParsing

        $params = @{ Lang = $uiLang; ManifestDir = $manifestTemp }
        if ($DryRun) { $params["DryRun"] = $true }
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
    $proc = Start-Process -FilePath $exePath -Wait -PassThru
    exit $proc.ExitCode
} finally {
    if (Test-Path $tempDir) {
        Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
