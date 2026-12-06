<#
.SYNOPSIS
    WinUtility DB Custom Power Plans PowerShell CLI (power.ps1) - Windows PowerShell 5.1+
    Consumes manifests/power_plans.json with strict Dry-Run by default, .pow backup,
    and identical CPU (X3D/Hybrid) / Laptop / Intel Arc guardrails as power_engine.rs.
#>
[CmdletBinding()]
param(
    [string]$Plan = "",
    [Alias("Profile")]
    [string]$ProfileId = "",
    [switch]$Apply,
    [switch]$DryRun,
    [switch]$ListOnly,
    [switch]$Rollback,
    [switch]$CleanupOrphans,
    [string]$Lang = "",
    [string]$ManifestDir = ""
)

$ErrorActionPreference = "Stop"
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
        $cand = Join-Path $ExplicitDir "power_plans.json"
        if (Test-Path $cand) { return $cand }
    }
    if (-not [string]::IsNullOrWhiteSpace($PSScriptRoot)) {
        $cand = Join-Path (Split-Path -Parent $PSScriptRoot) "manifests\power_plans.json"
        if (Test-Path $cand) { return $cand }
    }
    $cwdCand = Join-Path (Get-Location).Path "manifests\power_plans.json"
    if (Test-Path $cwdCand) { return $cwdCand }
    throw "Could not locate manifests/power_plans.json"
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

function Invoke-PowerCfg {
    param([string[]]$Arguments)
    $out = & powercfg.exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) {
        $detail = ($out | Out-String).Trim()
        throw "powercfg.exe $($Arguments -join ' ') failed (exit ${LASTEXITCODE}): $detail"
    }
    return $out
}

$uiLang = Resolve-UiLang -Requested $Lang
$manifest = Get-Content -LiteralPath (Resolve-ManifestPath $ManifestDir) -Raw -Encoding UTF8 | ConvertFrom-Json

# Detect hardware guardrails
$cpuName = ""
try {
    $cpuName = (Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Name)
} catch { $null = $_ }
$isDualX3d = ($cpuName -match '7900X3D|7950X3D|9900X3D|9950X3D')
$isIntelHybrid = ($cpuName -match 'Intel.*(Core.*Ultra|i[3579]-1[234]\d{3}|Core.*[3579]\s+1\d{2}[A-Z])')
$hasBattery = Test-IsLaptopSystem
$hasArc = $false
try {
    $hasArc = [bool](Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'Intel.*Arc.*(A\d{3}|B\d{3}|Pro)' })
} catch { $null = $_ }

Write-Host "=== WinUtility DB Power Engine CLI (DryRun=$IsDryRun | X3D=$isDualX3d | Hybrid=$isIntelHybrid | Laptop=$hasBattery | Arc=$hasArc) ===" -ForegroundColor Cyan

if ($ListOnly) {
    foreach ($p in $manifest.plans) {
        $desc = $p.i18n.$uiLang.summary
        Write-Host (" - {0,-28} [{1}] AC:{2} DC:{3}" -f $p.display_name, $p.profile_link, $p.cpu_min_max_ac, $p.cpu_min_max_dc)
        if ($desc) { Write-Host ("   {0}" -f $desc) -ForegroundColor DarkGray }
    }
    exit 0
}

$backupDir = Join-Path $env:LOCALAPPDATA "WinUtilityDB\backups\power_backups"
if (-not [string]::IsNullOrWhiteSpace($env:ProgramData)) {
    $progBackup = Join-Path $env:ProgramData "WinUtilityDB\backups\power_backups"
    if ($IsDryRun -and (-not (Test-Path $progBackup))) {
        $backupDir = $progBackup
    } else {
        try {
            New-Item -ItemType Directory -Path $progBackup -Force | Out-Null
            $probe = Join-Path $progBackup ".ps_probe"
            [IO.File]::WriteAllText($probe, "ok")
            Remove-Item -Path $probe -Force -ErrorAction SilentlyContinue
            $backupDir = $progBackup
        } catch { $null = $_ }
    }
}
$powBackup = Join-Path $backupDir "prev_plan.pow"
$metaBackup = Join-Path $backupDir "power_rollback.json"

if ($Rollback) {
    if (-not (Test-Path $metaBackup)) {
        Write-Warning "No power rollback record found at $metaBackup"
        exit 0
    }
    $rec = Get-Content -LiteralPath $metaBackup -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($IsDryRun) {
        Write-Host "[DRY-RUN] powercfg /setactive $($rec.original_guid)" -ForegroundColor DarkCyan
    } else {
        $restoredGuid = $rec.original_guid
        & powercfg.exe /setactive $restoredGuid 2>&1 | Out-Null
        if (($LASTEXITCODE -ne 0) -and (-not [string]::IsNullOrWhiteSpace($rec.pow_backup_path)) -and (Test-Path -LiteralPath $rec.pow_backup_path)) {
            $impOut = (Invoke-PowerCfg -Arguments @("/import", $rec.pow_backup_path)) -join " "
            $impMatch = [regex]::Match($impOut, '([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})')
            if ($impMatch.Success) {
                $restoredGuid = $impMatch.Groups[1].Value
            }
            Invoke-PowerCfg -Arguments @("/setactive", $restoredGuid) | Out-Null
        } elseif ($LASTEXITCODE -ne 0) {
            throw "Failed to restore original active scheme $restoredGuid (exit $LASTEXITCODE)."
        }
        Write-Host "[OK] Restored original active scheme $restoredGuid" -ForegroundColor Green
    }
    exit 0
}

if ($CleanupOrphans) {
    $lines = powercfg.exe /list
    foreach ($line in $lines) {
        $guidMatch = [regex]::Match($line, '([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})')
        $isManaged = ($line -match '\[WinUtility DB\]') -or ($line -match '\[AegisWin\]') -or ($line -match '\[WinForge\]')
        $isActive = $line.TrimEnd().EndsWith('*')
        if ($guidMatch.Success -and $isManaged -and (-not $isActive)) {
            $g = $guidMatch.Groups[1].Value
            if ($IsDryRun) {
                Write-Host "[DRY-RUN] powercfg /delete $g" -ForegroundColor DarkCyan
            } else {
                Invoke-PowerCfg -Arguments @("/delete", $g) | Out-Null
                Write-Host "[OK] Deleted orphan scheme $g" -ForegroundColor Green
            }
        }
    }
    exit 0
}

$targetPlan = $null
if (-not [string]::IsNullOrWhiteSpace($Plan)) {
    $targetPlan = $manifest.plans | Where-Object { $_.id -eq $Plan } | Select-Object -First 1
} elseif (-not [string]::IsNullOrWhiteSpace($ProfileId)) {
    $targetPlan = $manifest.plans | Where-Object { $_.profile_link -eq $ProfileId } | Select-Object -First 1
} else {
    $targetPlan = $manifest.plans | Where-Object { $_.id -eq "plan_balanced_pro" } | Select-Object -First 1
}

if ($null -eq $targetPlan) { throw "Power plan not found." }
if ($targetPlan.hardware_guardrails.block_on_battery_only -and $hasBattery) {
    throw "LaptopGuardrailViolation: '$($targetPlan.id)' is blocked on laptop/battery systems."
}

$baseGuid = if ($isDualX3d -or $isIntelHybrid -or $hasBattery) { $targetPlan.base_scheme_rules.ryzen_x3d_or_intel_hybrid } else { $targetPlan.base_scheme_rules.default }
$activeOut = (powercfg.exe /getactivescheme) -join " "
$activeMatch = [regex]::Match($activeOut, '([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})')
$currentActiveGuid = if ($activeMatch.Success) { $activeMatch.Groups[1].Value } else { "381b4222-f694-41f0-9685-ff5bb260df2e" }
$isCurrentManaged = ($activeOut -match '\[WinUtility DB\]') -or ($activeOut -match '\[AegisWin\]') -or ($activeOut -match '\[WinForge\]')

$origGuid = $currentActiveGuid
$preservingOriginal = $false
if ($isCurrentManaged -and (Test-Path -LiteralPath $metaBackup)) {
    try {
        $prevRec = Get-Content -LiteralPath $metaBackup -Raw -Encoding UTF8 | ConvertFrom-Json
        if (-not [string]::IsNullOrWhiteSpace($prevRec.original_guid)) {
            $origGuid = $prevRec.original_guid
            if ((-not [string]::IsNullOrWhiteSpace($prevRec.pow_backup_path)) -and (Test-Path -LiteralPath $prevRec.pow_backup_path)) {
                $powBackup = $prevRec.pow_backup_path
                $preservingOriginal = $true
            }
        }
    } catch { $null = $_ }
}

if ($IsDryRun) {
    if (-not $preservingOriginal) {
        Write-Host "[DRY-RUN] powercfg /export '$powBackup' $origGuid" -ForegroundColor DarkCyan
    } else {
        Write-Host "[DRY-RUN] Preserve existing original backup $powBackup (GUID $origGuid)" -ForegroundColor DarkCyan
    }
    Write-Host "[DRY-RUN] Clone base=$baseGuid -> '$($targetPlan.display_name)'" -ForegroundColor DarkCyan
    foreach ($s in $targetPlan.settings) {
        if ($isDualX3d -and (($s.setting -eq '0cc5b647-c1df-4637-891a-dec35c318583') -or ($s.setting -eq '5d76a2ca-e8c0-402f-a133-2158492d58ad') -or ($s.setting -eq '893dee8e-2bef-41e0-89c6-b55d0929964c'))) {
            Write-Host "[DRY-RUN] [X3D GUARD] Skipped $($s.setting)" -ForegroundColor Yellow
            continue
        }
        $acVal = $s.ac
        if ($hasArc -and ($s.setting -eq 'ee12f906-d277-404b-b6da-e5fa1a576df5') -and ($acVal -eq 0)) { $acVal = 1 }
        Write-Host "[DRY-RUN] powercfg /setacvalueindex ... $($s.setting) $acVal & /setdcvalueindex ... $($s.dc)" -ForegroundColor DarkCyan
    }
    exit 0
}

New-Item -ItemType Directory -Path $backupDir -Force | Out-Null
if (-not $preservingOriginal) {
    if (Test-Path -LiteralPath $powBackup) {
        Remove-Item -LiteralPath $powBackup -Force -ErrorAction SilentlyContinue
    }
    Invoke-PowerCfg -Arguments @("/export", $powBackup, $origGuid) | Out-Null
}
$newGuid = [Guid]::NewGuid().ToString()
if ($targetPlan.stock_only) {
    $newGuid = "381b4222-f694-41f0-9685-ff5bb260df2e"
} else {
    Invoke-PowerCfg -Arguments @("/duplicatescheme", $baseGuid, $newGuid) | Out-Null
    Invoke-PowerCfg -Arguments @("/changename", $newGuid, $targetPlan.display_name, $targetPlan.i18n.en.summary) | Out-Null
    foreach ($s in $targetPlan.settings) {
        if ($isDualX3d -and (($s.setting -eq '0cc5b647-c1df-4637-891a-dec35c318583') -or ($s.setting -eq '5d76a2ca-e8c0-402f-a133-2158492d58ad') -or ($s.setting -eq '893dee8e-2bef-41e0-89c6-b55d0929964c'))) { continue }
        $acVal = $s.ac
        if ($hasArc -and ($s.setting -eq 'ee12f906-d277-404b-b6da-e5fa1a576df5') -and ($acVal -eq 0)) { $acVal = 1 }
        try { Invoke-PowerCfg -Arguments @("/setacvalueindex", $newGuid, $s.subgroup, $s.setting, "$acVal") | Out-Null } catch { $null = $_ }
        try { Invoke-PowerCfg -Arguments @("/setdcvalueindex", $newGuid, $s.subgroup, $s.setting, "$($s.dc)") | Out-Null } catch { $null = $_ }
    }
}
Invoke-PowerCfg -Arguments @("/setactive", $newGuid) | Out-Null
@{
    original_guid = $origGuid
    created_or_activated_guid = $newGuid
    plan_id = $targetPlan.id
    pow_backup_path = $powBackup
    saved_at = (Get-Date).ToUniversalTime().ToString("o")
} | ConvertTo-Json -Depth 10 | Set-Content -Path $metaBackup -Encoding UTF8
Write-Host "[OK] Activated $($targetPlan.display_name) ($newGuid)" -ForegroundColor Green
