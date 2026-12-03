<#
.SYNOPSIS
    WinUtility DB Cleanup & Debloat PowerShell CLI (clean.ps1) — Windows PowerShell 5.1+
    Consumes the shared declarative manifests/cleanup_targets.json with strict Dry-Run by default
    and identical ProtectedPaths & ReparsePoint guardrails as the Rust cleanup-engine crate.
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
    if ($CandidatePath -match '\.\.') { return $true }
    $low = $CandidatePath.Trim().Replace('/', '\').TrimEnd('\').ToLowerInvariant()

    # Must have an explicit Windows drive root + subfolder (e.g. C:\foo)
    if ($low -notmatch '^[a-z]:\\.+') { return $true }

    if ($low -match '\\windows\\prefetch($|\\)') { return $true }
    if ($low -match '\\windows\\system32($|\\)') { return $true }
    if ($low -match '\\windows\\syswow64($|\\)') { return $true }
    if ($low -match '\\windows\\winsxs($|\\)') { return $true }
    if ($low -match '\\driverstore($|\\)') { return $true }
    if ($low -eq 'c:\windows' -or $low -eq 'c:\users' -or $low -eq 'c:\programdata') { return $true }
    if ($low -match '^c:\\program files($|\\)' -or $low -match '^c:\\program files \(x86\)($|\\)') { return $true }
    if ($low -match '^c:\\programdata\\winutilitydb($|\\)' -or $low -match '^c:\\programdata\\aegiswin($|\\)' -or $low -match '^c:\\programdata\\winforge($|\\)') { return $true }

    $sacred = @("desktop", "documents", "downloads", "pictures", "videos", "music", "onedrive", "saved games", ".ssh")
    $segs = $low -split '\\'
    if ($segs.Count -gt 1) {
        for ($i = 1; $i -lt $segs.Count; $i++) {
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
        if (Get-CimInstance -ClassName Win32_Battery -ErrorAction SilentlyContinue) { return $true }
        $enc = Get-CimInstance -ClassName Win32_SystemEnclosure -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($enc -and $enc.ChassisTypes) {
            foreach ($ct in $enc.ChassisTypes) {
                if ($ct -in @(8, 9, 10, 14, 30, 31, 32)) { return $true }
            }
        }
    } catch { $null = $_ }
    return $false
}

function Test-WindowsUpdateRebootPending {
    Test-Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired"
}

function Measure-SafeDirectory {
    param([string]$Path, [int]$MinAgeHours = 0, [string]$SpecialKind = "")
    if (Test-ProtectedPath $Path) {
        return [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
    }
    try {
        if (-not (Test-Path -LiteralPath $Path -ErrorAction Stop)) {
            return [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
        }
        $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            return [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
        }
        $cutoff = if ($MinAgeHours -gt 0) { (Get-Date).AddHours(-$MinAgeHours) } else { [DateTime]::MaxValue }
        $bytes = [int64]0
        $files = 0
        $isThumb = ($SpecialKind -eq "thumbnail_cache")
        if (-not $item.PSIsContainer) {
            if ($isThumb -and ($item.Name -notlike "thumbcache_*.db")) {
                return [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
            }
            if ($MinAgeHours -eq 0 -or $item.LastWriteTime -lt $cutoff) {
                return [PSCustomObject]@{ Bytes = [int64]$item.Length; Files = 1 }
            }
            return [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
        }
        Get-ChildItem -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { return }
            if (Test-ProtectedPath $_.FullName) { return }
            if (-not $_.PSIsContainer) {
                if ($isThumb -and ($_.Name -notlike "thumbcache_*.db")) { return }
                if ($MinAgeHours -eq 0 -or $_.LastWriteTime -lt $cutoff) {
                    $bytes += $_.Length
                    $files++
                }
            }
        }
        return [PSCustomObject]@{ Bytes = $bytes; Files = $files }
    } catch {
        return [PSCustomObject]@{ Bytes = [int64]0; Files = 0 }
    }
}

$uiLang = Resolve-UiLang -Requested $Lang
$manifestPath = Resolve-ManifestPath -ExplicitDir $ManifestDir
$manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
$isLaptop = Test-IsLaptopSystem
$rebootPending = Test-WindowsUpdateRebootPending

Write-Host "=== WinUtility DB Deep Cleanup & Debloat CLI (DryRun=$IsDryRun | Laptop=$isLaptop | RebootPending=$rebootPending) ===" -ForegroundColor Cyan

$selectedTargets = @()
if (-not [string]::IsNullOrWhiteSpace($ProfileId) -and $manifest.profile_presets.$ProfileId) {
    $preset = $manifest.profile_presets.$ProfileId
    $selectedTargets = $manifest.targets | Where-Object { $preset.target_ids -contains $_.id }
    Write-Host "Preset [$ProfileId] -> $($selectedTargets.Count) cleanup targets" -ForegroundColor Yellow
} else {
    $selectedTargets = $manifest.targets | Where-Object { $_.default_selected }
}

$totalBytes = [int64]0
foreach ($t in $selectedTargets) {
    $label = $t.i18n.$uiLang.name
    if ([string]::IsNullOrWhiteSpace($label)) { $label = $t.id }
    if ($t.special_kind -eq "hiberfil_desktop" -and $isLaptop) {
        Write-Host (" - [{0}] {1,-42} [BLOCKED: Laptop Shield]" -f $t.level, $label) -ForegroundColor Yellow
        continue
    }
    if ($t.special_kind -eq "win_update_cache" -and $rebootPending) {
        Write-Host (" - [{0}] {1,-42} [SKIPPED: Pending Reboot]" -f $t.level, $label) -ForegroundColor Yellow
        continue
    }

    $tBytes = [int64]0
    $tFiles = 0
    $seen = @{}
    foreach ($pRaw in $t.paths) {
        $expanded = Expand-WinUtilityDbPath -Template $pRaw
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

if (-not $NonInteractive -and -not $IsDryRun) {
    $ans = Read-Host "Proceed with LIVE cleanup of listed paths? (y/N)"
    if ($ans -notin @("y", "Y", "s", "S")) {
        Write-Host "Cancelled by user." -ForegroundColor Yellow
        exit 0
    }
}

foreach ($t in $selectedTargets) {
    if ($t.special_kind -eq "hiberfil_desktop" -and $isLaptop) {
        Write-Warning "BLOCKED Laptop Shield: $($t.id)"
        continue
    }
    if ($t.special_kind -eq "win_update_cache" -and $rebootPending) {
        Write-Warning "SKIPPED pending reboot: $($t.id)"
        continue
    }

    $isThumb = ($t.special_kind -eq "thumbnail_cache")
    $seenApply = @{}
    foreach ($pRaw in $t.paths) {
        $expanded = Expand-WinUtilityDbPath -Template $pRaw
        $normKey = $expanded.TrimEnd('\').ToLowerInvariant()
        if ($seenApply.ContainsKey($normKey)) { continue }
        $seenApply[$normKey] = $true
        if (Test-ProtectedPath $expanded) {
            Write-Warning "BLOCKED ProtectedPath: $expanded"
            continue
        }
        try {
            if (-not (Test-Path -LiteralPath $expanded -ErrorAction Stop)) { continue }
            $rootItem = Get-Item -LiteralPath $expanded -Force -ErrorAction Stop
            if ($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                Write-Warning "SKIPPED ReparsePoint root: $expanded"
                continue
            }
        } catch {
            continue
        }
        $cutoff = if ([int]$t.min_age_hours -gt 0) { (Get-Date).AddHours(-[int]$t.min_age_hours) } else { [DateTime]::MaxValue }
        if ($IsDryRun) {
            Write-Host "[DRY-RUN] Would clean contents of $expanded (min_age=$($t.min_age_hours)h)" -ForegroundColor DarkCyan
        } else {
            Get-ChildItem -LiteralPath $expanded -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object {
                if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { return }
                if (Test-ProtectedPath $_.FullName) { return }
                if (-not $_.PSIsContainer) {
                    if ($isThumb -and ($_.Name -notlike "thumbcache_*.db")) { return }
                    if ([int]$t.min_age_hours -eq 0 -or $_.LastWriteTime -lt $cutoff) {
                        try { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue } catch { $null = $_ }
                    }
                }
            }
            Write-Host "[LIVE] Cleaned $expanded" -ForegroundColor Green
        }
    }
}
