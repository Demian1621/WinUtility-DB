<#
.SYNOPSIS
    WinUtility DB Launcher (bootstrap.ps1) - Compatible with Windows PowerShell 5.1+
    1) Default Mode (Chris Titus style): Smart SHA-256 cache in LocalAppData; opens instantly with 0 MB download when up to date.
    2) -Install Mode: Installs WinUtility DB to Program Files, adds Start Menu / Windows Search shortcut, and launches it.
    3) -NoBinary Mode: Runs pure PowerShell bilingual TUI reading the exact same manifests/*.json.
    4) -Menu Mode: Shows interactive [1/2/3] launcher menu.
#>
[CmdletBinding()]
param(
    [switch]$Install,
    [switch]$Uninstall,
    [switch]$NoBinary,
    [switch]$DryRun,
    [switch]$Menu,
    [switch]$ForceDownload,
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

function Get-ExpectedSha256 {
    param([string]$SumsFile, [string]$AssetName)
    $expectedLine = Get-Content -Path $SumsFile | Where-Object { $_ -match ("\s+" + [regex]::Escape($AssetName) + "$") } | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($expectedLine)) {
        throw "SHA256SUMS.txt does not contain an entry for $AssetName"
    }
    $expectedHash = ($expectedLine.Trim() -split "\s+")[0].ToLowerInvariant()
    if ($expectedHash -notmatch '^[0-9a-f]{64}$') {
        throw "Invalid SHA-256 format in SHA256SUMS.txt for $AssetName"
    }
    return $expectedHash
}

function Assert-DownloadedSha256 {
    param([string]$SumsFile, [string]$FilePath, [string]$AssetName)
    $expectedHash = Get-ExpectedSha256 -SumsFile $SumsFile -AssetName $AssetName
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
    if ($Menu) { $argList += "-Menu" }
    if ($ForceDownload) { $argList += "-ForceDownload" }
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
        (Join-Path $env:LOCALAPPDATA "Programs\WinUtility DB"),
        (Join-Path $env:LOCALAPPDATA "WinUtilityDB\cache")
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
        Write-Host "[DRY-RUN] Would remove WinUtility DB install/cache directories, Start Menu shortcuts, and Uninstall registry entry" -ForegroundColor Yellow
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
        Write-Host "[OK] WinUtility DB desinstalado del sistema y cache limpiada." -ForegroundColor Green
    } else {
        Write-Host "[OK] WinUtility DB uninstalled from system and cache cleared." -ForegroundColor Green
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
    if ($SourceExePath -ne $targetExe) {
        Copy-Item -Path $SourceExePath -Destination $targetExe -Force
    }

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
        $displayVer = if ($Version -ne "latest") { $Version.TrimStart("v") } else { "0.2.0" }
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

if ($Menu -and (-not $NoBinary) -and (-not $Install) -and (-not $DryRun)) {
    Write-Host ""
    if ($uiLang -eq "es") {
        Write-Host "=== WinUtility DB Lanzador ===" -ForegroundColor Cyan
        Write-Host "1) Ejecutar ahora (Cache inteligente SHA-256)"
        Write-Host "2) Instalar en Windows (Program Files + acceso en Menu Inicio / Busqueda)"
        Write-Host "3) Modo Puro PowerShell TUI (-NoBinary, sin descargar .exe)"
        $choice = Read-Host "Elegi una opcion [1/2/3] (Enter = 1)"
    } else {
        Write-Host "=== WinUtility DB Launcher ===" -ForegroundColor Cyan
        Write-Host "1) Run now (Smart SHA-256 Cache)"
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

# Smart Cached Direct Launch Mode (Chris Titus style: zero download if SHA-256 matches)
$exeName = "winutility-db-x86_64-windows.exe"
$sumsName = "SHA256SUMS.txt"
$cacheDir = Join-Path $env:LOCALAPPDATA "WinUtilityDB\cache"
$cacheExe = Join-Path $cacheDir "winutility-db.exe"
$installedExe = Join-Path (Join-Path $env:ProgramFiles "WinUtility DB") "winutility-db.exe"
$hasInstalled = Test-Path -LiteralPath $installedExe
$hasCached = Test-Path -LiteralPath $cacheExe
$existingCandidate = if ($hasInstalled) { $installedExe } elseif ($hasCached) { $cacheExe } else { $null }

if ($DryRun) {
    Write-Host "[DRY-RUN] Smart SHA-256 cache dir: $cacheDir (existing local candidate: $(if ($existingCandidate) { $existingCandidate } else { 'none' }))" -ForegroundColor Yellow
    Write-Host "[DRY-RUN] Would check $releaseBase/$sumsName (~600 bytes) and only download $exeName if missing or SHA-256 differs" -ForegroundColor Yellow
    if ($Install) {
        $null = Install-WinUtilityDbBinary -SourceExePath $cacheExe -IsDryRun
    }
    exit 0
}

$tempDir = Join-Path $env:TEMP ("WinUtilityDB_" + [Guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
$sumsPath = Join-Path $tempDir $sumsName
$tmpExePath = Join-Path $tempDir $exeName

try {
    $expectedHash = $null
    $networkOk = $true
    try {
        Invoke-WebRequest -Uri "$releaseBase/$sumsName" -OutFile $sumsPath -UseBasicParsing
        $expectedHash = Get-ExpectedSha256 -SumsFile $sumsPath -AssetName $exeName
    } catch {
        $networkOk = $false
        if ($existingCandidate) {
            if ($uiLang -eq "es") {
                Write-Host "[WinUtility DB] Sin conexion a GitHub; abriendo copia local en cache: $existingCandidate" -ForegroundColor Yellow
            } else {
                Write-Host "[WinUtility DB] Offline / GitHub unreachable; launching cached local copy: $existingCandidate" -ForegroundColor Yellow
            }
            $proc = Start-Process -FilePath $existingCandidate -PassThru
            exit 0
        }
        throw
    }

    $localHash = $null
    if ($existingCandidate -and (-not $ForceDownload)) {
        try {
            $localHash = (Get-FileHash -LiteralPath $existingCandidate -Algorithm SHA256).Hash.ToLowerInvariant()
        } catch { $localHash = $null }
    }

    $targetToRun = $null
    if (($localHash) -and ($localHash -eq $expectedHash)) {
        if ($uiLang -eq "es") {
            Write-Host "[OK] WinUtility DB actualizado (en cache SHA-256, 0 MB descargados)." -ForegroundColor Green
        } else {
            Write-Host "[OK] WinUtility DB is up to date (cached SHA-256 match, 0 MB downloaded)." -ForegroundColor Green
        }
        if ($Install -and (-not $hasInstalled)) {
            $targetToRun = Install-WinUtilityDbBinary -SourceExePath $existingCandidate
        } else {
            $targetToRun = $existingCandidate
        }
    } else {
        if ($uiLang -eq "es") {
            Write-Host "[WinUtility DB] Descargando nueva version y verificando SHA-256..." -ForegroundColor Cyan
        } else {
            Write-Host "[WinUtility DB] Downloading latest release and verifying SHA-256..." -ForegroundColor Cyan
        }
        Invoke-WebRequest -Uri "$releaseBase/$exeName" -OutFile $tmpExePath -UseBasicParsing
        $actualHash = Assert-DownloadedSha256 -SumsFile $sumsPath -FilePath $tmpExePath -AssetName $exeName
        Write-Host "[OK] SHA-256 verified: $actualHash" -ForegroundColor Green

        New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null
        Copy-Item -LiteralPath $tmpExePath -Destination $cacheExe -Force

        if ($Install -or $hasInstalled) {
            $targetToRun = Install-WinUtilityDbBinary -SourceExePath $cacheExe
        } else {
            $targetToRun = $cacheExe
        }
    }

    Start-Process -FilePath $targetToRun | Out-Null
    exit 0
} finally {
    if (Test-Path $tempDir) {
        Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
