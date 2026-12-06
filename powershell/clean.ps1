<#
.SYNOPSIS
    WinUtility DB Deep Cleanup & Debloat PowerShell CLI (clean.ps1) - Windows PowerShell 5.1+
    Consumes the shared declarative manifests/cleanup_targets.json with strict Dry-Run by default
    and identical ProtectedPaths & iterative ReparsePoint guardrails as the Rust cleanup-engine crate.
#>
[CmdletBinding()]
param(
    [Alias("Profile")]
    [string]$ProfileId = "",
    [switch]$Apply,
    [switch]$DryRun,
    [switch]$ListOnly,
    [switch]$NonInteractive,
    [string]$Lang = "",
    [string]$ManifestDir = ""
)

$ErrorActionPreference = "Stop"

# Strict Dry-Run by default unless -Apply is explicitly passed
$IsDryRun = if ($DryRun) { $true } elseif ($Apply) { $false } else { $true }

function Resolve-UiLang {
    param([string]$Requested)
    if ($Requested -eq "es" -or $Requested -eq "en") { return $Requested }
    try {
        if ((Get-Culture).TwoLetterISOLanguageName.ToLowerInvariant() -eq "es") { return "es" }
    } catch { $null = $_ }
    return "en"
}

function Resolve-ManifestPath {
    param([string]$ExplicitDir)
    if (-not [string]::IsNullOrWhiteSpace($ExplicitDir)) {
        $cand = Join-Path $ExplicitDir "cleanup_targets.json"
        if (Test-Path $cand) { return $cand }
    }
    if (-not [string]::IsNullOrWhiteSpace($PSScriptRoot)) {
        $cand = Join-Path (Split-Path -Parent $PSScriptRoot) "manifests\cleanup_targets.json"
        if (Test-Path $cand) { return $cand }
    }
    $cwdCand = Join-Path (Get-Location).Path "manifests\cleanup_targets.json"
    if (Test-Path $cwdCand) { return $cwdCand }
    throw "Could not locate manifests/cleanup_targets.json"
}

function Test-ProtectedPath {
    param([string]$CandidatePath)
    if ([string]::IsNullOrWhiteSpace($CandidatePath)) { return $true }
    if ($CandidatePath.IndexOf([char]0) -ge 0) { return $true }
    $stripped = $CandidatePath.Trim() -replace '^\\\\\?\\', ''
    if ($stripped -match '\.\.') { return $true }
    $low = $stripped.Replace('/', '\').TrimEnd('\').ToLowerInvariant()

    # Must have an explicit Windows drive root + subfolder (e.g. C:\foo)
    if ($low -notmatch '^[a-z]:\\.+') { return $true }

    if ($low -match '\\windows\\prefetch($|\\)') { return $true }
    if ($low -match '\\windows\\system32($|\\)') { return $true }
    if ($low -match '\\windows\\syswow64($|\\)') { return $true }
    if ($low -match '\\windows\\winsxs($|\\)') { return $true }
    if ($low -match '\\driverstore($|\\)') { return $true }

    # Drive-agnostic OS roots and ProgramData self-protection
    if ($low -match '^[a-z]:\\(windows|users|programdata)$') { return $true }
    if ($low -match '^[a-z]:\\programdata\\(winutilitydb|aegiswin|winforge)($|\\)') { return $true }

    # Program Files protected unless targeting exact Steam CEF htmlcache
    if (($low -match '^[a-z]:\\program files($|\\)') -or ($low -match '^[a-z]:\\program files \(x86\)($|\\)')) {
        if ($low -notmatch '^[a-z]:\\program files( \(x86\))?\\steam\\config\\htmlcache($|\\)') {
            return $true
        }
    }

    # Protect user profile roots & broad AppData ancestors
    if ($low -match '^[a-z]:\\users\\[^\\]+$') { return $true }
    if ($low -match '^[a-z]:\\users\\[^\\]+\\appdata(\\(local|locallow|roaming))?$') { return $true }

    $sacred = @("desktop", "documents", "downloads", "pictures", "videos", "music", "onedrive", "saved games", ".ssh")
    $segs = $low -split '\\'
    if ($segs.Count -gt 1) {
        $startIdx = if (($segs.Count -ge 3) -and ($segs[1] -eq "users")) { 3 } else { 1 }
        for ($i = $startIdx; $i -lt $segs.Count; $i++) {
            if ($sacred -contains $segs[$i]) { return $true }
        }
        $sensitiveFiles = @(
            "cookies", "cookies.sqlite", "login data", "login data for account",
            "logins.json", "key4.db", "key3.db", "bookmarks", "bookmarks.bak",
            "history", "places.sqlite", "web data", "cert9.db", "local state"
        )
        if ($sensitiveFiles -contains $segs[$segs.Count - 1]) { return $true }
    }
    return $false
}

function Expand-WinUtilityDbPath {
    param([string]$Template)
    [Environment]::ExpandEnvironmentVariables($Template)
}

function Test-IsLaptopSystem {
    try {
        $enc = Get-CimInstance -ClassName Win32_SystemEnclosure -ErrorAction SilentlyContinue | Select-Object -First 1
        if (($enc) -and ($enc.ChassisTypes)) {
            foreach ($ct in $enc.ChassisTypes) {
                if ($ct -in @(8, 9, 10, 11, 14, 30, 31, 32)) { return $true }
            }
            foreach ($ct in $enc.ChassisTypes) {
                if ($ct -in @(3, 4, 5, 6, 7, 13, 15, 16, 35, 36)) { return $false }
            }
        }
        if (Get-CimInstance -ClassName Win32_Battery -ErrorAction SilentlyContinue) { return $true }
    } catch { $null = $_ }
    return $false
}

function Test-WindowsUpdateRebootPending {
    Test-Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired"
}

function Invoke-SafeTreeWalk {
    param(
        [string]$RootPath,
        [int]$MinAgeHours = 0,
        [string]$SpecialKind = "",
        [scriptblock]$OnFile
    )
    if (Test-ProtectedPath $RootPath) { return }
    try {
        if (-not (Test-Path -LiteralPath $RootPath -ErrorAction Stop)) { return }
        $rootItem = Get-Item -LiteralPath $RootPath -Force -ErrorAction Stop
        if ($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) { return }
    } catch {
        return
    }

    $cutoff = if ($MinAgeHours -gt 0) { (Get-Date).AddHours(-$MinAgeHours) } else { [DateTime]::MaxValue }
    $isThumb = ($SpecialKind -eq "thumbnail_cache")

    if (-not $rootItem.PSIsContainer) {
        if ($isThumb -and ($rootItem.Name -notlike "thumbcache_*.db")) { return }
        if (($MinAgeHours -eq 0) -or ($rootItem.LastWriteTime -lt $cutoff)) {
            & $OnFile $rootItem
        }
        return
    }

    # Explicit stack traversal WITHOUT -Recurse so NTFS junctions/symlinks are NEVER entered
    $stack = New-Object 'System.Collections.Generic.Stack[string]'
    $stack.Push($RootPath)
    while ($stack.Count -gt 0) {
        $dir = $stack.Pop()
        if (Test-ProtectedPath $dir) { continue }
        $children = Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue
        foreach ($child in $children) {
            if ($child.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            if (Test-ProtectedPath $child.FullName) { continue }
            if ($child.PSIsContainer) {
                $stack.Push($child.FullName)
            } else {
                if ($isThumb -and ($child.Name -notlike "thumbcache_*.db")) { continue }
                if (($MinAgeHours -eq 0) -or ($child.LastWriteTime -lt $cutoff)) {
                    & $OnFile $child
                }
            }
        }
    }
}

function Measure-SafeDirectory {
    param([string]$Path, [int]$MinAgeHours = 0, [string]$SpecialKind = "")
    $state = [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
    Invoke-SafeTreeWalk -RootPath $Path -MinAgeHours $MinAgeHours -SpecialKind $SpecialKind -OnFile {
        param($fileInfo)
        $state.Bytes += [int64]$fileInfo.Length
        $state.Files++
    }
    return $state
}

function Get-RunningProcessLookup {
    $running = @{}
    try {
        Get-Process -ErrorAction SilentlyContinue | ForEach-Object {
            if (-not [string]::IsNullOrWhiteSpace($_.ProcessName)) {
                $running[$_.ProcessName.ToLowerInvariant()] = $true
            }
        }
    } catch { $null = $_ }
    return $running
}

function Get-BrowserCachePaths {
    param([hashtable]$RunningProcs)
    $local = $env:LOCALAPPDATA
    $roaming = $env:APPDATA
    $paths = New-Object System.Collections.ArrayList

    $chromiumDefs = @(
        @{ Proc = "chrome"; Base = (Join-Path $local "Google\Chrome\User Data") },
        @{ Proc = "msedge"; Base = (Join-Path $local "Microsoft\Edge\User Data") },
        @{ Proc = "brave"; Base = (Join-Path $local "BraveSoftware\Brave-Browser\User Data") },
        @{ Proc = "vivaldi"; Base = (Join-Path $local "Vivaldi\User Data") }
    )
    foreach ($def in $chromiumDefs) {
        if ($RunningProcs.ContainsKey($def.Proc)) { continue }
        if (-not (Test-Path -LiteralPath $def.Base)) { continue }
        $profiles = Get-ChildItem -LiteralPath $def.Base -Directory -Force -ErrorAction SilentlyContinue | Where-Object { ($_.Name -eq "Default") -or ($_.Name -like "Profile *") }
        foreach ($prof in $profiles) {
            foreach ($sub in @("Cache", "Code Cache", "GPUCache")) {
                $cand = Join-Path $prof.FullName $sub
                if (Test-Path -LiteralPath $cand) { [void]$paths.Add($cand) }
            }
        }
    }

    $geckoDefs = @(
        @{ Proc = "firefox"; Base = (Join-Path $local "Mozilla\Firefox\Profiles") },
        @{ Proc = "zen"; Base = (Join-Path $local "Zen\Profiles") },
        @{ Proc = "librewolf"; Base = (Join-Path $local "LibreWolf\Profiles") }
    )
    foreach ($gd in $geckoDefs) {
        if ($RunningProcs.ContainsKey($gd.Proc)) { continue }
        if (-not (Test-Path -LiteralPath $gd.Base)) { continue }
        $gProfs = Get-ChildItem -LiteralPath $gd.Base -Directory -Force -ErrorAction SilentlyContinue
        foreach ($gp in $gProfs) {
            $c2 = Join-Path $gp.FullName "cache2\entries"
            if (Test-Path -LiteralPath $c2) { [void]$paths.Add($c2) }
        }
    }
    return @($paths)
}

function Get-HeavyAppCachePaths {
    param([hashtable]$RunningProcs)
    $local = $env:LOCALAPPDATA
    $roaming = $env:APPDATA
    $paths = New-Object System.Collections.ArrayList
    $defs = @(
        @{ Procs = @("discord", "vesktop"); Path = (Join-Path $roaming "discord\Cache") },
        @{ Procs = @("discord", "vesktop"); Path = (Join-Path $roaming "discord\Code Cache") },
        @{ Procs = @("spotify"); Path = (Join-Path $local "Spotify\Browser\Cache") },
        @{ Procs = @("steam", "steamwebhelper"); Path = "C:\Program Files (x86)\Steam\config\htmlcache" },
        @{ Procs = @("epicgameslauncher"); Path = (Join-Path $local "EpicGamesLauncher\Saved\webcache") },
        @{ Procs = @("code"); Path = (Join-Path $roaming "Code\CachedData") }
    )
    foreach ($d in $defs) {
        $busy = $false
        foreach ($p in $d.Procs) {
            if ($RunningProcs.ContainsKey($p)) { $busy = $true; break }
        }
        if ($busy) { continue }
        if (Test-Path -LiteralPath $d.Path) { [void]$paths.Add($d.Path) }
    }
    return @($paths)
}

function Get-TargetResolvedPaths {
    param($Target, [hashtable]$RunningProcs)
    $list = New-Object System.Collections.ArrayList
    foreach ($pRaw in $Target.paths) {
        [void]$list.Add((Expand-WinUtilityDbPath -Template $pRaw))
    }
    switch ([string]$Target.special_kind) {
        "browsers_multi" {
            foreach ($p in (Get-BrowserCachePaths -RunningProcs $RunningProcs)) { [void]$list.Add($p) }
        }
        "heavy_apps" {
            foreach ($p in (Get-HeavyAppCachePaths -RunningProcs $RunningProcs)) { [void]$list.Add($p) }
        }
        "dev_caches" {
            foreach ($p in @(
                (Join-Path $env:LOCALAPPDATA "npm-cache"),
                (Join-Path $env:APPDATA "npm-cache"),
                (Join-Path $env:LOCALAPPDATA "pip\Cache"),
                (Join-Path $env:USERPROFILE ".cargo\registry\cache"),
                (Join-Path $env:LOCALAPPDATA "NuGet\v3-cache")
            )) {
                if (Test-Path -LiteralPath $p) { [void]$list.Add($p) }
            }
        }
        "shader_cache" {
            $localLow = Join-Path (Split-Path -Parent $env:LOCALAPPDATA) "LocalLow"
            foreach ($p in @(
                (Join-Path $env:LOCALAPPDATA "NVIDIA\DXCache"),
                (Join-Path $env:LOCALAPPDATA "NVIDIA\GLCache"),
                (Join-Path $localLow "NVIDIA\PerDriverVersion\DXCache"),
                (Join-Path $env:LOCALAPPDATA "AMD\DxCache"),
                (Join-Path $env:LOCALAPPDATA "AMD\GLCache"),
                (Join-Path $localLow "Intel\ShaderCache"),
                (Join-Path $env:LOCALAPPDATA "D3DSCache")
            )) {
                if (Test-Path -LiteralPath $p) { [void]$list.Add($p) }
            }
        }
    }
    return @($list)
}

$uiLang = Resolve-UiLang -Requested $Lang
$manifestPath = Resolve-ManifestPath -ExplicitDir $ManifestDir
$manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
$isLaptop = Test-IsLaptopSystem
$rebootPending = Test-WindowsUpdateRebootPending
$runningProcs = Get-RunningProcessLookup

Write-Host "=== WinUtility DB Deep Cleanup & Debloat CLI (DryRun=$IsDryRun | Laptop=$isLaptop | RebootPending=$rebootPending) ===" -ForegroundColor Cyan

$selectedTargets = @()
if (-not [string]::IsNullOrWhiteSpace($ProfileId)) {
    $presetProp = $manifest.profile_presets.PSObject.Properties[$ProfileId]
    if ($null -eq $presetProp) {
        $validProfiles = ($manifest.profile_presets.PSObject.Properties | ForEach-Object { $_.Name }) -join ", "
        throw "Unknown cleanup profile '$ProfileId'. Valid profiles: $validProfiles"
    }
    $preset = $presetProp.Value
    $selectedTargets = @($manifest.targets | Where-Object { $preset.target_ids -contains $_.id })
    Write-Host "Preset [$ProfileId] -> $($selectedTargets.Count) cleanup targets" -ForegroundColor Yellow
    $appxCount = if ($preset.appx_ids) { @($preset.appx_ids).Count } else { 0 }
    $servCount = if ($preset.servicing_actions) { @($preset.servicing_actions).Count } else { 0 }
    if (($appxCount -gt 0) -or ($servCount -gt 0)) {
        Write-Host "[INFO] Preset also lists $appxCount AppX & $servCount servicing items (handled by WinUtility DB desktop app; clean.ps1 executes filesystem cleanup only)." -ForegroundColor DarkCyan
    }
} else {
    $selectedTargets = @($manifest.targets | Where-Object { $_.default_selected })
}

$totalBytes = [int64]0
foreach ($t in $selectedTargets) {
    $label = $t.i18n.$uiLang.name
    if ([string]::IsNullOrWhiteSpace($label)) { $label = $t.id }
    if (($t.special_kind -eq "hiberfil_desktop") -and $isLaptop) {
        Write-Host (" - [{0}] {1,-42} [BLOCKED: Laptop Shield]" -f $t.level, $label) -ForegroundColor Yellow
        continue
    }
    if (($t.special_kind -eq "win_update_cache") -and $rebootPending) {
        Write-Host (" - [{0}] {1,-42} [SKIPPED: Pending Reboot]" -f $t.level, $label) -ForegroundColor Yellow
        continue
    }
    if ($t.special_kind -eq "hiberfil_desktop") {
        $sysDrive = if ($env:SystemDrive) { $env:SystemDrive } else { "C:" }
        $hibPath = Join-Path ($sysDrive + "\") "hiberfil.sys"
        $hibBytes = [int64]0
        $hibFiles = 0
        if (Test-Path -LiteralPath $hibPath) {
            try {
                $hibBytes = [int64](Get-Item -LiteralPath $hibPath -Force -ErrorAction Stop).Length
                $hibFiles = 1
            } catch { $null = $_ }
        }
        $totalBytes += $hibBytes
        $mb = [Math]::Round($hibBytes / 1MB, 2)
        Write-Host (" - [{0}] {1,-42} {2,8} MB ({3} files)" -f $t.level, $label, $mb, $hibFiles)
        continue
    }
    if ($t.special_kind -eq "recycle_bin") {
        $rbBytes = [int64]0
        $rbCount = 0
        try {
            $shellApp = New-Object -ComObject Shell.Application
            $rbFolder = $shellApp.NameSpace(0xA)
            if ($rbFolder) {
                foreach ($rbItem in $rbFolder.Items()) {
                    $rbCount++
                    $rbBytes += [int64]$rbItem.Size
                }
            }
        } catch { $null = $_ }
        $totalBytes += $rbBytes
        $mb = [Math]::Round($rbBytes / 1MB, 2)
        Write-Host (" - [{0}] {1,-42} {2,8} MB ({3} items)" -f $t.level, $label, $mb, $rbCount)
        continue
    }

    $tBytes = [int64]0
    $tFiles = 0
    $seen = @{}
    foreach ($expanded in (Get-TargetResolvedPaths -Target $t -RunningProcs $runningProcs)) {
        $normKey = $expanded.TrimEnd('\').ToLowerInvariant()
        if ($seen.ContainsKey($normKey)) { continue }
        $seen[$normKey] = $true
        $stat = Measure-SafeDirectory -Path $expanded -MinAgeHours ([int]$t.min_age_hours) -SpecialKind ([string]$t.special_kind)
        $tBytes += $stat.Bytes
        $tFiles += $stat.Files
    }
    $totalBytes += $tBytes
    $mb = [Math]::Round($tBytes / 1MB, 2)
    Write-Host (" - [{0}] {1,-42} {2,8} MB ({3} files)" -f $t.level, $label, $mb, $tFiles)
}

$totalMb = [Math]::Round($totalBytes / 1MB, 2)
Write-Host ("Total recoverable detected: {0} MB" -f $totalMb) -ForegroundColor Green

if ($ListOnly) { exit 0 }

if ((-not $NonInteractive) -and (-not $IsDryRun)) {
    $ans = Read-Host "Proceed with LIVE cleanup of listed paths? (y/N)"
    if ($ans -notin @("y", "Y", "s", "S")) {
        Write-Host "Cancelled by user." -ForegroundColor Yellow
        exit 0
    }
}

foreach ($t in $selectedTargets) {
    if (($t.special_kind -eq "hiberfil_desktop") -and $isLaptop) {
        Write-Warning "BLOCKED Laptop Shield: $($t.id)"
        continue
    }
    if (($t.special_kind -eq "win_update_cache") -and $rebootPending) {
        Write-Warning "SKIPPED pending reboot: $($t.id)"
        continue
    }
    if ($t.special_kind -eq "hiberfil_desktop") {
        if ($IsDryRun) {
            Write-Host "[DRY-RUN] powercfg.exe -h off" -ForegroundColor DarkCyan
        } else {
            & powercfg.exe -h off | Out-Null
            if ($LASTEXITCODE -ne 0) {
                Write-Warning "powercfg.exe -h off failed (exit $LASTEXITCODE)"
            } else {
                Write-Host "[LIVE] Disabled hibernation (powercfg -h off)" -ForegroundColor Green
            }
        }
        continue
    }
    if ($t.special_kind -eq "recycle_bin") {
        if ($IsDryRun) {
            Write-Host "[DRY-RUN] Clear-RecycleBin -Force" -ForegroundColor DarkCyan
        } else {
            Clear-RecycleBin -Force -ErrorAction SilentlyContinue
            Write-Host "[LIVE] Emptied Recycle Bin" -ForegroundColor Green
        }
        continue
    }

    $stoppedServices = New-Object System.Collections.ArrayList
    if ((-not $IsDryRun) -and ($t.requires_service_stop) -and ($t.requires_service_stop.Count -gt 0)) {
        foreach ($svcName in $t.requires_service_stop) {
            $svcObj = Get-Service -Name $svcName -ErrorAction SilentlyContinue
            if (($svcObj) -and ($svcObj.Status -eq [System.ServiceProcess.ServiceControllerStatus]::Running)) {
                try {
                    Stop-Service -Name $svcName -Force -ErrorAction Stop
                    [void]$stoppedServices.Add($svcName)
                } catch {
                    Write-Warning "Could not stop service ${svcName}: $_"
                }
            }
        }
    }

    try {
        $seenApply = @{}
        foreach ($expanded in (Get-TargetResolvedPaths -Target $t -RunningProcs $runningProcs)) {
            $normKey = $expanded.TrimEnd('\').ToLowerInvariant()
            if ($seenApply.ContainsKey($normKey)) { continue }
            $seenApply[$normKey] = $true
            if (Test-ProtectedPath $expanded) {
                Write-Warning "BLOCKED ProtectedPath: $expanded"
                continue
            }
            if ($IsDryRun) {
                Write-Host "[DRY-RUN] Would safely clean contents of $expanded (min_age=$($t.min_age_hours)h)" -ForegroundColor DarkCyan
            } else {
                $deletedCount = 0
                Invoke-SafeTreeWalk -RootPath $expanded -MinAgeHours ([int]$t.min_age_hours) -SpecialKind ([string]$t.special_kind) -OnFile {
                    param($fileInfo)
                    try {
                        Remove-Item -LiteralPath $fileInfo.FullName -Force -ErrorAction SilentlyContinue
                        $script:cleanStepRemoved++
                    } catch { $null = $_ }
                }
                $null = $deletedCount
                Write-Host "[LIVE] Cleaned $expanded" -ForegroundColor Green
            }
        }
    } finally {
        foreach ($svcName in $stoppedServices) {
            try {
                Start-Service -Name $svcName -ErrorAction SilentlyContinue
            } catch { $null = $_ }
        }
    }
}
