<div align="center">

<img src="docs/assets/winutility-db-banner.svg" alt="WinUtility DB — Hardware-Aware Windows 10/11 Precision Optimizer" width="100%" />

<p>
  <strong>English</strong> · <a href="README.es.md">Español</a> · <a href="https://demian1621.github.io/WinUtility-DB/">🌐 Website</a> · <a href="https://github.com/Demian1621/WinUtility-DB/releases/latest">⬇️ Latest Release</a>
</p>

<p>
  <a href="https://github.com/Demian1621/WinUtility-DB/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Demian1621/WinUtility-DB/ci.yml?branch=main&style=flat-square&logo=githubactions&label=CI" alt="CI Status" /></a>
  <a href="https://github.com/Demian1621/WinUtility-DB/releases"><img src="https://img.shields.io/github/v/release/Demian1621/WinUtility-DB?style=flat-square&color=06B6D4" alt="Latest Release" /></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(x64)-0078D4?style=flat-square&logo=windows" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Rust-Stable%20MSVC-DEA584?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Tauri-v2%20%2B%20React%2019-24C8DB?style=flat-square&logo=tauri" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-10B981?style=flat-square" alt="License" />
</p>

</div>

---

**WinUtility DB** is an auditable, hardware-aware optimization, debloating, package management, and custom ISO workbench for **Windows 10 (22H2 / LTSC)** and **Windows 11 (23H2 / 24H2 / 25H2+)**.

Instead of opaque registry batch scripts or placebo "FPS boosters," WinUtility DB probes your real silicon (`RtlGetVersion`, `CPUID`, `DXGI`, `SMBIOS`, `PCI AllocConfig`) and drives every change from declarative JSON manifests with **Dry-Run simulation**, **Write-Ahead Log (WAL) crash recovery**, and **atomic 1-click Rollback**.

---

## Quick Start

### Option 1 — Portable Desktop App or Terminal TUI (1-line PowerShell)

```powershell
irm https://raw.githubusercontent.com/Demian1621/WinUtility-DB/main/powershell/bootstrap.ps1 | iex
```

`bootstrap.ps1` verifies the release artifact against `SHA256SUMS.txt` over TLS 1.2 before execution, or runs in pure **PowerShell Fallback TUI (`-NoBinary`)** using the exact same `manifests/*.json`:

```powershell
# Pure PowerShell TUI without downloading an .exe (supports -DryRun simulation)
powershell -NoProfile -ExecutionPolicy Bypass -File powershell\bootstrap.ps1 -NoBinary -DryRun
```

### Option 2 — Standalone Portable Binary

Download `winutility-db-x86_64-windows.exe` from [**GitHub Releases**](https://github.com/Demian1621/WinUtility-DB/releases/latest) and verify its SHA-256 checksum against `SHA256SUMS.txt`.

---

## Key Capabilities

| Module | What It Does |
| :--- | :--- |
| **Hardware Probe (`hardware-probe`)** | Native detection of exact Windows build/LTSC edition, CPU P/E-Core & **AMD Ryzen X3D** topology, GPU & **Resizable BAR (ReBAR)** state, RAM channel/DIMM layout, chassis/battery wear (SMBIOS + WMI), PCIe MSI capability, and kernel anti-cheats (**Vanguard / FACEIT**). |
| **10 Master Profiles + Inspector `(i)`** | 6 progressive profiles (*Essential → Barebone*) and 4 specialized profiles (*Laptop/Battery*, *Creators/Dev*, *Privacy/Anti-AI*, *Low Spec*), covering **71 auditable tweaks** with OS/hardware filtering and transparent registry/service action inspection. |
| **App Hub (`package-hub`)** | Unified **WinGet / Chocolatey / Scoop** manager with **305+ verified packages**, **18 Curated Packs** with **Lite / Base / Full** tiers (including **11 Gamer Ecosystem packs** covering **Riot Client + Vanguard**, AAA multi-store, Sandbox/Mods, Retro Emulation, and Streaming), FOSS filters, and exact installed detection. |
| **Deep Cleanup & Debloat (`cleanup-engine`)** | Parallel anti-symlink/anti-junction (`FILE_ATTRIBUTE_REPARSE_POINT`) scanner, sacred-path guardrails, inactive/stale (>30d) orphan safety checks, superseded-only OEM driver listing (`pnputil`), AppX tier debloating with **OneDrive file guard** & immutable Edge WebView2 protection. |
| **Power Engine & Deep Hardware** | 10 hardware-calibrated power schemes (`.pow` backup before apply), automatic AC/DC & game-boost switcher, **Laptop Shield** (blocks `Ultimate Performance` / `powercfg -h off` on laptops), **Intel Arc ASPM** protection, 3-mode MPO, CPU Boost mode, PCIe MSI, and OLED idle guardrail. |
| **Config, Startup, DNS & Repairs** | Reversible **Startup Manager** (`StartupApproved`), **DNS + DoH** quick switcher with backup & per-adapter Nagle latency toggle, selective Windows Update profiles, **GPU driver block**, 8 SFC/DISM/network repairs, Windows Features, GPU shader cleaner, and 14 classic control panels. |
| **ISO Studio (`iso-studio`)** | Streaming SHA-256 verification, hardened `autounattend.xml` generator (SAM username sanitization, TPM/MS-Account bypass options), and offline `DISM / oscdimg` builder protecting WebView2 and Game Bar. |
| **Snapshots + WAL Rollback** | Optional Windows System Restore Point + atomic JSON snapshot backups (`Write-Through` + `MoveFileExW`), startup crash recovery banner (WAL), and atomic 1-click full restore from `%ProgramData%\WinUtilityDB\backups`. |

---

## Safety & Zero-Myths Guarantee

WinUtility DB strictly enforces engineering guardrails across Rust, UI, and PowerShell:

- **Zero Placebos:** `bcdedit /set useplatformclock true` (HPET), disabling `pagefile.sys`, `ClearPageFileAtShutdown = 1`, or permanently disabling Windows Defender are **strictly prohibited**.
- **Ryzen X3D Dual-CCD Protection:** Preserves Xbox Game Bar, Game Mode (`amd3dvcache`), and Balanced scheduling/core-parking rules so 3D V-Cache thread assignment never breaks.
- **Laptop Shield:** Automatically blocks `hiberfil.sys` removal, `IDLEDISABLE = 1`, and extreme desktop-only power throttling on battery-equipped systems.
- **Anti-Corrosion Cleanup:** Never touches `C:\Windows\Prefetch`, `DriverStore`, `Desktop`/`Documents`/`Downloads`/`OneDrive`/`.ssh`, browser `Cookies`/`Login Data`/`History`, offline Spotify music (`Spotify\Storage`), running browser/Electron caches, or folders containing executables, saves, or password vaults.

---

## Architecture

```mermaid
flowchart LR
    M["manifests/*.json<br/>(Single Source of Truth)"] --> CORE["core-engine<br/>(Evaluator, WAL, Power, Updates)"]
    M --> HUB["package-hub<br/>(305+ Apps, 18 Tiered Packs)"]
    M --> CLN["cleanup-engine<br/>(Guardrails, AppX, Orphans)"]
    M --> PS["powershell/*.ps1<br/>(Dual Bootstrap & TUI 5.1+)"]
    HW["hardware-probe<br/>(CPUID, DXGI, SMBIOS, Win32)"] --> CORE
    HW --> CLN
    ISO["iso-studio<br/>(DISM, oscdimg, autounattend)"] --> TAURI["src-tauri (winutility-db)<br/>Tauri v2 IPC Router"]
    CORE --> TAURI
    HUB --> TAURI
    CLN --> TAURI
    TAURI --> UI["ui/ (React 19 + TypeScript + Tailwind v4)<br/>Obsidian Precision"]
```

---

## Build from Source

Prerequisites: Windows 10/11 (x64), Rust MSVC toolchain (`stable-x86_64-pc-windows-msvc`), Node.js 20+, and Microsoft Edge WebView2 Runtime.

```powershell
# 1. Install frontend dependencies and verify TypeScript + Vite build
npm --prefix ui ci
npm --prefix ui run build

# 2. Run Clippy (strict -D warnings) and full workspace test suite
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Run in safe development Dry-Run mode
cargo run --bin winutility-db

# 4. Build standalone production binary (custom-protocol + UAC Admin manifest)
cargo build --release --bin winutility-db --features custom-protocol,uac-admin
```

For manual VM & hardware QA steps, see [docs/TESTING_MATRIX.md](docs/TESTING_MATRIX.md).  
For vulnerability reporting or contribution guidelines, see [SECURITY.md](SECURITY.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

---

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
