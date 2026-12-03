<#
.SYNOPSIS
    WinUtility DB Pure PowerShell Fallback TUI (fallback-tui.ps1) — Windows PowerShell 5.1+
    Reads the exact same manifests/tweaks.json, profiles.json and locales/*.json as the Rust engine.
#>
[CmdletBinding()]
param(
    [Alias("Profile")]
    [string]$ProfileId = "",
    [switch]$DryRun,
    [switch]$ListProfiles,
    [switch]$RevertLast,
    [switch]$NonInteractive,
    [string]$Lang = "",
    [string]$ManifestDir = ""
)

$ErrorActionPreference = "Stop"

function Resolve-UiLang {
    param([string]$Requested)
    if ($Requested -eq "es" -or $Requested -eq "en") { return $Requested }
    try {
        if ((Get-Culture).TwoLetterISOLanguageName.ToLowerInvariant() -eq "es") { return "es" }
    } catch { $null = $_ }
    return "en"
}

function Resolve-ManifestDirectory {
    param([string]$ExplicitDir)
    if (-not [string]::IsNullOrWhiteSpace($ExplicitDir) -and (Test-Path (Join-Path $ExplicitDir "tweaks.json"))) {
        return $ExplicitDir
    }
    $scriptRoot = $PSScriptRoot
    if (-not [string]::IsNullOrWhiteSpace($scriptRoot)) {
        $candidate = Join-Path (Split-Path -Parent $scriptRoot) "manifests"
        if (Test-Path (Join-Path $candidate "tweaks.json")) {
            return $candidate
        }
    }
    $cwdCandidate = Join-Path (Get-Location).Path "manifests"
    if (Test-Path (Join-Path $cwdCandidate "tweaks.json")) {
        return $cwdCandidate
    }
    throw "Could not locate manifests directory (tweaks.json / profiles.json)."
}

function Get-BackupDirectory {
    $progData = $env:ProgramData
    if (-not [string]::IsNullOrWhiteSpace($progData)) {
        $cand = Join-Path $progData "WinUtilityDB\backups"
        try {
            New-Item -ItemType Directory -Path $cand -Force | Out-Null
            $probe = Join-Path $cand ".ps_probe"
            [IO.File]::WriteAllText($probe, "ok")
            Remove-Item -Path $probe -Force -ErrorAction SilentlyContinue
            return $cand
        } catch { $null = $_ }
    }
    $local = Join-Path $env:LOCALAPPDATA "WinUtilityDB\backups"
    New-Item -ItemType Directory -Path $local -Force | Out-Null
    return $local
}

function Get-SystemContext {
    $cv = Get-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion" -ErrorAction SilentlyContinue
    $build = 0
    if ($cv -and $cv.CurrentBuild) { [void][int]::TryParse([string]$cv.CurrentBuild, [ref]$build) }
    $osTag = if ($build -ge 22000) { "win11" } else { "win10" }

    $cpuName = ""
    try { $cpuName = (Get-CimInstance -ClassName Win32_Processor | Select-Object -First 1).Name } catch { $null = $_ }
    $cpuVendor = if ($cpuName -match "AMD|Ryzen") { "amd" } elseif ($cpuName -match "Intel") { "intel" } else { "unknown" }
    $has3dVcache = Test-Path "HKLM:\SYSTEM\CurrentControlSet\Services\amd3dvcache"
    $ryzenX3d = ($cpuVendor -eq "amd") -and (($cpuName -match '7900X3D|7950X3D|9900X3D|9950X3D') -or $has3dVcache)

    $gpuVendors = @()
    try {
        $gpus = Get-CimInstance -ClassName Win32_VideoController
        foreach ($g in $gpus) {
            $n = ([string]$g.Name).ToUpperInvariant()
            if ($n -match "NVIDIA") { $gpuVendors += "nvidia" }
            elseif ($n -match "AMD|RADEON") { $gpuVendors += "amd" }
            elseif ($n -match "INTEL") { $gpuVendors += "intel" }
        }
    } catch { $null = $_ }

    $hasBattery = $false
    try {
        if (Get-CimInstance -ClassName Win32_Battery -ErrorAction SilentlyContinue) { $hasBattery = $true }
    } catch { $null = $_ }
    $portableChassis = $false
    try {
        $enc = Get-CimInstance -ClassName Win32_SystemEnclosure -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($enc -and $enc.ChassisTypes) {
            foreach ($ct in $enc.ChassisTypes) {
                if ($ct -in @(8, 9, 10, 14, 30, 31, 32)) { $portableChassis = $true }
            }
        }
    } catch { $null = $_ }

    $formFactor = if ($hasBattery -or $portableChassis) { "laptop" } else { "desktop" }

    return @{
        os_tag = $osTag
        build = $build
        cpu_vendor = $cpuVendor
        ryzen_x3d = $ryzenX3d
        gpu_vendors = $gpuVendors
        form_factor = $formFactor
        laptop_shield = ($formFactor -eq "laptop")
    }
}

function Convert-HivePrefix {
    param([string]$Hive)
    if ($Hive -eq "HKCU") { return "HKCU:" }
    return "HKLM:"
}

function Find-GpuClassSubkey {
    param([string]$VendorMatch)
    $baseRel = "SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"
    $baseReg = "HKLM:\" + $baseRel
    $results = @()
    if (-not (Test-Path $baseReg)) { return $results }
    $target = ([string]$VendorMatch).ToUpperInvariant()
    Get-ChildItem -Path $baseReg -ErrorAction SilentlyContinue | ForEach-Object {
        $props = Get-ItemProperty -Path $_.PSPath -ErrorAction SilentlyContinue
        if ($null -eq $props) { return }
        $pUp = ([string]$props.ProviderName).ToUpperInvariant()
        $dUp = ([string]$props.DriverDesc).ToUpperInvariant()
        $isMatch = if ($target -eq "AMD") {
            ($pUp -match "AMD|ATI") -or ($dUp -match "RADEON")
        } elseif ($target -eq "NVIDIA") {
            ($pUp -match "NVIDIA") -or ($dUp -match "NVIDIA")
        } elseif ($target -eq "INTEL") {
            ($pUp -match "INTEL") -or ($dUp -match "INTEL")
        } else {
            ($pUp -like "*$target*") -or ($dUp -like "*$target*")
        }
        if ($isMatch) {
            $results += ($baseRel + "\" + $_.PSChildName)
        }
    }
    return $results
}

function Test-TweakCompatible {
    param($Tweak, $Sys)
    if ($Tweak.os_support -notcontains $Sys.os_tag) { return $false }
    if ($null -ne $Tweak.min_build -and $Sys.build -lt [int]$Tweak.min_build) { return $false }
    if ($null -ne $Tweak.max_build -and $Sys.build -gt [int]$Tweak.max_build) { return $false }
    if ($Tweak.guard -eq "ryzen_x3d" -and $Sys.ryzen_x3d) { return $false }

    $hf = $Tweak.hardware_filter
    if ($null -ne $hf) {
        if ($hf.exclude_form_factors -and ($hf.exclude_form_factors -contains $Sys.form_factor)) { return $false }
        if ($hf.form_factor -and $hf.form_factor.Count -gt 0 -and ($hf.form_factor -notcontains $Sys.form_factor)) { return $false }
        if ($hf.cpu_vendor -and $hf.cpu_vendor.Count -gt 0 -and ($hf.cpu_vendor -notcontains $Sys.cpu_vendor)) { return $false }
        if ($hf.gpu_vendor -and $hf.gpu_vendor.Count -gt 0) {
            $matchedGpu = $false
            foreach ($gv in $hf.gpu_vendor) {
                if ($Sys.gpu_vendors -contains $gv) { $matchedGpu = $true }
            }
            if (-not $matchedGpu) { return $false }
        }
    }
    return $true
}

function Invoke-ProfileApply {
    param($ProfileObj, $TweaksMap, $Sys, [bool]$IsDryRun, [string]$BackupDir)

    $snapshotEntries = New-Object System.Collections.ArrayList
    $appliedTweaks = New-Object System.Collections.ArrayList
    $prefix = if ($IsDryRun) { "[DRY-RUN] " } else { "" }

    foreach ($tid in $ProfileObj.tweak_ids) {
        $tw = $TweaksMap[$tid]
        if ($null -eq $tw) { continue }
        if (-not (Test-TweakCompatible -Tweak $tw -Sys $Sys)) {
            Write-Host "  [SKIP] $tid (OS/Hardware/Guard)" -ForegroundColor DarkGray
            continue
        }

        [void]$appliedTweaks.Add($tid)
        foreach ($act in $tw.actions) {
            if ($act.type -eq "registry") {
                $regPath = (Convert-HivePrefix $act.hive) + "\" + $act.path
                $prevVal = $null
                $existed = $false
                if (Test-Path $regPath) {
                    $item = Get-ItemProperty -Path $regPath -Name $act.value_name -ErrorAction SilentlyContinue
                    if ($null -ne $item) {
                        $prevVal = $item.$($act.value_name)
                        $existed = $true
                    }
                }
                [void]$snapshotEntries.Add(@{
                    entry_type = "registry"
                    tweak_id = $tid
                    hive = $act.hive
                    path = $act.path
                    value_name = $act.value_name
                    existed = $existed
                    previous_value = $prevVal
                    value_type = $act.value_type
                    new_value = $act.apply_value
                })

                Write-Host "  ${prefix}SET $($act.hive)\$($act.path)\$($act.value_name) -> $($act.apply_value)" -ForegroundColor Cyan
                if (-not $IsDryRun) {
                    if (-not (Test-Path $regPath)) {
                        New-Item -Path $regPath -Force | Out-Null
                    }
                    $propType = if ($act.value_type -eq "dword") { "DWord" } elseif ($act.value_type -eq "qword") { "QWord" } elseif ($act.value_type -eq "expand_sz") { "ExpandString" } else { "String" }
                    New-ItemProperty -Path $regPath -Name $act.value_name -Value $act.apply_value -PropertyType $propType -Force | Out-Null
                }
            } elseif ($act.type -eq "registry_bitmask") {
                $targetPaths = if (-not [string]::IsNullOrWhiteSpace($act.vendor_match)) {
                    Find-GpuClassSubkey -VendorMatch $act.vendor_match
                } else {
                    @($act.path)
                }
                foreach ($tp in $targetPaths) {
                    $regPath = (Convert-HivePrefix $act.hive) + "\" + $tp
                    $prevVal = $null
                    $existed = $false
                    if (Test-Path $regPath) {
                        $item = Get-ItemProperty -Path $regPath -Name $act.value_name -ErrorAction SilentlyContinue
                        if ($null -ne $item) {
                            $prevVal = $item.$($act.value_name)
                            $existed = $true
                        }
                    }
                    if ($act.only_if_exists -and -not $existed) { continue }
                    $baseNum = if ($existed) { [uint32]$prevVal } else { [uint32]0 }
                    $maskNum = [uint32]$act.mask
                    $updated = if ($act.set_bits) { $baseNum -bor $maskNum } else { $baseNum -band (-bnot $maskNum) }

                    [void]$snapshotEntries.Add(@{
                        entry_type = "registry"
                        tweak_id = $tid
                        hive = $act.hive
                        path = $tp
                        value_name = $act.value_name
                        existed = $existed
                        previous_value = $prevVal
                        value_type = "dword"
                        new_value = [int64]$updated
                    })
                    Write-Host "  ${prefix}BITMASK $($act.hive)\$tp\$($act.value_name) -> $updated" -ForegroundColor Cyan
                    if (-not $IsDryRun) {
                        if (-not (Test-Path $regPath)) {
                            New-Item -Path $regPath -Force | Out-Null
                        }
                        New-ItemProperty -Path $regPath -Name $act.value_name -Value $updated -PropertyType DWord -Force | Out-Null
                    }
                }
            } elseif ($act.type -eq "registry_gpu_class") {
                $subkeys = Find-GpuClassSubkey -VendorMatch $act.vendor_match
                foreach ($tp in $subkeys) {
                    $regPath = "HKLM:\" + $tp
                    $prevVal = $null
                    $existed = $false
                    if (Test-Path $regPath) {
                        $item = Get-ItemProperty -Path $regPath -Name $act.value_name -ErrorAction SilentlyContinue
                        if ($null -ne $item) {
                            $prevVal = $item.$($act.value_name)
                            $existed = $true
                        }
                    }
                    if ($act.only_if_exists -and -not $existed) { continue }
                    [void]$snapshotEntries.Add(@{
                        entry_type = "registry"
                        tweak_id = $tid
                        hive = "HKLM"
                        path = $tp
                        value_name = $act.value_name
                        existed = $existed
                        previous_value = $prevVal
                        value_type = "dword"
                        new_value = $act.apply_value
                    })
                    Write-Host "  ${prefix}GPU_CLASS HKLM\$tp\$($act.value_name) -> $($act.apply_value)" -ForegroundColor Cyan
                    if (-not $IsDryRun) {
                        New-ItemProperty -Path $regPath -Name $act.value_name -Value $act.apply_value -PropertyType DWord -Force | Out-Null
                    }
                }
            } elseif ($act.type -eq "service") {
                $svcRegPath = "HKLM:\SYSTEM\CurrentControlSet\Services\$($act.service_name)"
                if (-not (Test-Path $svcRegPath)) { continue }
                $startVal = (Get-ItemProperty -Path $svcRegPath -Name "Start" -ErrorAction SilentlyContinue).Start
                $prevStartup = if ($startVal -eq 2) { "Automatic" } elseif ($startVal -eq 3) { "Manual" } elseif ($startVal -eq 4) { "Disabled" } else { $null }
                [void]$snapshotEntries.Add(@{
                    entry_type = "service"
                    tweak_id = $tid
                    service_name = $act.service_name
                    previous_startup = $prevStartup
                    new_startup = $act.apply_startup
                })
                Write-Host "  ${prefix}SERVICE $($act.service_name) -> $($act.apply_startup)" -ForegroundColor Yellow
                if (-not $IsDryRun) {
                    $st = if ($act.apply_startup -eq "disabled") { "Disabled" } elseif ($act.apply_startup -eq "manual") { "Manual" } else { "Automatic" }
                    Set-Service -Name $act.service_name -StartupType $st -ErrorAction SilentlyContinue
                }
            } else {
                Write-Host "  ${prefix}ACTION $($act.type) ($tid)" -ForegroundColor DarkCyan
            }
        }
    }

    $snapObj = @{
        id = [Guid]::NewGuid().ToString()
        created_at = (Get-Date).ToUniversalTime().ToString("o")
        label = "PS-TUI: $($ProfileObj.id)"
        dry_run = $IsDryRun
        status = if ($IsDryRun) { "dry_run_simulated" } else { "active" }
        tweak_ids = @($appliedTweaks)
        entries = @($snapshotEntries)
    }

    if (-not $IsDryRun) {
        $snapFile = Join-Path $BackupDir ("ps_" + (Get-Date -Format "yyyyMMdd_HHmmss") + ".json")
        $snapObj | ConvertTo-Json -Depth 8 | Set-Content -Path $snapFile -Encoding UTF8
        Write-Host "[OK] Snapshot saved: $snapFile" -ForegroundColor Green
    } else {
        Write-Host "[DRY-RUN] Simulation finished ($($appliedTweaks.Count) applicable tweaks, 0 system changes)." -ForegroundColor Green
    }
}

function Invoke-RevertLast {
    param([string]$BackupDir, [bool]$IsDryRun)
    $files = Get-ChildItem -Path $BackupDir -Filter "ps_*.json" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending
    $latest = $null
    $snap = $null
    foreach ($f in $files) {
        try {
            $parsed = Get-Content -Path $f.FullName -Raw | ConvertFrom-Json
            if ($parsed.status -eq "active" -or ($IsDryRun -and $parsed.status -eq "dry_run_simulated")) {
                $latest = $f
                $snap = $parsed
                break
            }
        } catch { $null = $_ }
    }
    if ($null -eq $snap) {
        Write-Host "No active PowerShell snapshots found in $BackupDir" -ForegroundColor Yellow
        return
    }
    $prefix = if ($IsDryRun -or $snap.dry_run) { "[DRY-RUN] " } else { "" }

    for ($i = $snap.entries.Count - 1; $i -ge 0; $i--) {
        $e = $snap.entries[$i]
        if ($e.entry_type -eq "registry") {
            $regPath = (Convert-HivePrefix $e.hive) + "\" + $e.path
            Write-Host "  ${prefix}REVERT $($e.hive)\$($e.path)\$($e.value_name)" -ForegroundColor Cyan
            if (-not $IsDryRun -and -not $snap.dry_run) {
                if ($e.existed) {
                    New-ItemProperty -Path $regPath -Name $e.value_name -Value $e.previous_value -Force | Out-Null
                } else {
                    Remove-ItemProperty -Path $regPath -Name $e.value_name -ErrorAction SilentlyContinue
                }
            }
        } elseif ($e.entry_type -eq "service" -and $e.previous_startup) {
            Write-Host "  ${prefix}REVERT SERVICE $($e.service_name) -> $($e.previous_startup)" -ForegroundColor Yellow
            if (-not $IsDryRun -and -not $snap.dry_run) {
                Set-Service -Name $e.service_name -StartupType $e.previous_startup -ErrorAction SilentlyContinue
            }
        }
    }
    if (-not $IsDryRun -and -not $snap.dry_run) {
        $snap.status = "reverted"
        $snap | ConvertTo-Json -Depth 8 | Set-Content -Path $latest.FullName -Encoding UTF8
    }
    Write-Host "[OK] Revert completed for $($snap.label)" -ForegroundColor Green
}

$uiLang = Resolve-UiLang -Requested $Lang
$manifestDirResolved = Resolve-ManifestDirectory -ExplicitDir $ManifestDir
$tweaksJson = Get-Content -Path (Join-Path $manifestDirResolved "tweaks.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$profilesJson = Get-Content -Path (Join-Path $manifestDirResolved "profiles.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$localeJson = Get-Content -Path (Join-Path $manifestDirResolved ("locales\" + $uiLang + ".json")) -Raw -Encoding UTF8 | ConvertFrom-Json

$tweaksMap = @{}
foreach ($t in $tweaksJson.tweaks) { $tweaksMap[$t.id] = $t }

$sys = Get-SystemContext
$backupDir = Get-BackupDirectory

if ($ListProfiles) {
    foreach ($p in $profilesJson.profiles) {
        $pName = $localeJson.profiles.$($p.id).name
        Write-Host ("{0,-18} | L{1} | {2}" -f $p.id, $p.risk_level_num, $pName)
    }
    exit 0
}

if ($RevertLast) {
    Invoke-RevertLast -BackupDir $backupDir -IsDryRun:$DryRun
    exit 0
}

Write-Host "=== WinUtility DB PowerShell Fallback TUI ($uiLang) ===" -ForegroundColor Cyan
Write-Host ("OS: {0} (Build {1}) | CPU: {2} | X3D: {3} | Chassis: {4} | LaptopShield: {5}" -f $sys.os_tag, $sys.build, $sys.cpu_vendor, $sys.ryzen_x3d, $sys.form_factor, $sys.laptop_shield) -ForegroundColor Gray

if ([string]::IsNullOrWhiteSpace($ProfileId) -and -not $NonInteractive) {
    Write-Host ""
    $idx = 1
    foreach ($p in $profilesJson.profiles) {
        $pName = $localeJson.profiles.$($p.id).name
        Write-Host ("{0,2}) {1,-18} [L{2}] - {3}" -f $idx, $p.id, $p.risk_level_num, $pName)
        $idx++
    }
    Write-Host " R) Revert last snapshot | Q) Quit"
    $sel = Read-Host "Select profile"
    if ($sel -eq "Q" -or $sel -eq "q") { exit 0 }
    if ($sel -eq "R" -or $sel -eq "r") {
        Invoke-RevertLast -BackupDir $backupDir -IsDryRun:$DryRun
        exit 0
    }
    $num = 0
    if ([int]::TryParse($sel, [ref]$num) -and $num -ge 1 -and $num -le $profilesJson.profiles.Count) {
        $ProfileId = $profilesJson.profiles[$num - 1].id
    } else {
        $ProfileId = $sel
    }
}

if ([string]::IsNullOrWhiteSpace($ProfileId)) {
    $ProfileId = "standard"
}

$targetProfile = $profilesJson.profiles | Where-Object { $_.id -eq $ProfileId } | Select-Object -First 1
if ($null -eq $targetProfile) {
    throw "Unknown profile: $ProfileId"
}

Invoke-ProfileApply -ProfileObj $targetProfile -TweaksMap $tweaksMap -Sys $sys -IsDryRun:$DryRun -BackupDir $backupDir
