<div align="center">

<img src="docs/assets/winutility-db-banner.svg" alt="WinUtility DB — Optimizador de Precisión para Windows 10/11" width="100%" />

<p>
  <a href="README.md">English</a> · <strong>Español</strong> · <a href="https://demian1621.github.io/WinUtility-DB/">🌐 Sitio Web</a> · <a href="https://github.com/Demian1621/WinUtility-DB/releases/latest">⬇️ Última Versión</a>
</p>

<p>
  <a href="https://github.com/Demian1621/WinUtility-DB/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Demian1621/WinUtility-DB/ci.yml?branch=main&style=flat-square&logo=githubactions&label=CI" alt="CI Status" /></a>
  <a href="https://github.com/Demian1621/WinUtility-DB/releases"><img src="https://img.shields.io/github/v/release/Demian1621/WinUtility-DB?style=flat-square&color=06B6D4" alt="Latest Release" /></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(x64)-0078D4?style=flat-square&logo=windows" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Rust-Stable%20MSVC-DEA584?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Tauri-v2%20%2B%20React%2019-24C8DB?style=flat-square&logo=tauri" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Licencia-MIT%20%2F%20Apache--2.0-10B981?style=flat-square" alt="License" />
</p>

</div>

---

**WinUtility DB** es un optimizador, debloater, gestor unificado de aplicaciones y creador de ISOs para **Windows 10 (22H2 / LTSC)** y **Windows 11 (23H2 / 24H2 / 25H2+)** construido en **Rust + Tauri v2 + React 19**.

A diferencia de scripts opacos o falsos "aceleradores de FPS", WinUtility DB detecta tu hardware real (`RtlGetVersion`, `CPUID`, `DXGI`, `SMBIOS`, `PCI AllocConfig`) y ejecuta cada cambio desde manifiestos JSON declarativos con **simulación Dry-Run**, **recuperación WAL ante cortes** y **Rollback atómico en 1 clic**.

---

## Inicio Rápido

### Opción 1 — Lanzador Dual en PowerShell (1 línea)

```powershell
irm https://raw.githubusercontent.com/Demian1621/WinUtility-DB/main/powershell/bootstrap.ps1 | iex
```

`bootstrap.ps1` descarga y verifica el checksum contra `SHA256SUMS.txt` sobre TLS 1.2, o ejecuta la **TUI pura en PowerShell (`-NoBinary`)** leyendo los mismos `manifests/*.json`:

```powershell
# Modo TUI puro PowerShell sin descargar .exe (soporta -DryRun de simulación)
powershell -NoProfile -ExecutionPolicy Bypass -File powershell\bootstrap.ps1 -NoBinary -DryRun
```

### Opción 2 — Ejecutable Portable

Descargá `winutility-db-x86_64-windows.exe` desde [**GitHub Releases**](https://github.com/Demian1621/WinUtility-DB/releases/latest) y verificá su hash SHA-256 con `SHA256SUMS.txt`.

---

## Módulos Principales

| Módulo | Función |
| :--- | :--- |
| **Detección de Hardware (`hardware-probe`)** | Lectura nativa de SO/Build/LTSC, topología CPU (Intel Híbrido P/E y **AMD Ryzen X3D**), GPU y estado **Resizable BAR (ReBAR)**, RAM (SMBIOS Type 17), desgaste de batería WMI, dispositivos PCIe MSI y detección de anti-cheats (**Vanguard / FACEIT**). |
| **10 Perfiles Maestros + Inspector `(i)`** | 6 perfiles progresivos (*Necesario* → *Extrema*) y 4 especializados (*Laptop/Batería*, *Productividad/Creadores*, *Privacidad Anti-IA*, *Bajos Recursos*), cubriendo **71 ajustes auditables** con filtrado inteligente e inspección de cada clave/servicio antes de aplicar. |
| **App Hub (`package-hub`)** | Gestor unificado **WinGet / Chocolatey / Scoop** con **305+ apps verificadas**, **18 Packs Armados** con tamaños **Lite / Base / Full** (incluyendo **11 packs Gamer por estilo de juego** con **Riot Client + Vanguard**, AAA multi-tienda, Sandbox/Mods, Emulación Retro y Streaming), filtro FOSS y detección exacta de instaladas. |
| **Limpieza Profunda & Debloat (`cleanup-engine`)** | Escáner paralelo con protección anti-symlinks/junctions (`FILE_ATTRIBUTE_REPARSE_POINT`), guardrails de rutas sagradas, detector seguro de carpetas huérfanas (>30 días sin `.exe`/partidas/`.kdbx`), drivers OEM duplicados obsoletos (`pnputil`) y desinstalador AppX con **Escudo OneDrive** y WebView2 protegido. |
| **Motor de Energía & Hardware Profundo** | 10 planes calibrados (backup `.pow` previo), Auto-Switch AC/DC y detección de juegos, **Escudo Laptop**, protección **Intel Arc ASPM**, MPO de 3 modos, CPU Boost Mode, MSI Mode PCIe y guardrail anti-burn-in OLED. |
| **Config, Inicio, DNS y Reparaciones** | **Gestor de Inicio** reversible (`StartupApproved`), **cambiador rápido DNS + DoH** con respaldo y control **Nagle** por adaptador, perfiles de Windows Update, bloqueo de drivers GPU, 8 reparaciones SFC/DISM/Red, características de Windows, limpiador de shaders GPU y 14 paneles clásicos. |
| **ISO Studio (`iso-studio`)** | Verificación SHA-256 en streaming, generador endurecido de `autounattend.xml` (saneamiento de usuario SAM, bypass TPM/cuenta MS opcional) y pipeline offline `DISM / oscdimg` protegiendo WebView2 y Game Bar. |
| **Snapshots + Rollback WAL** | Punto de Restauración opcional + Snapshots JSON atómicos (`Write-Through` + `MoveFileExW`), detección de cierres inesperados (WAL) y restauración atómica en 1 clic desde `%ProgramData%\WinUtilityDB\backups`. |

---

## Garantía de Seguridad y Cero Placebos

- **Cero Mitos:** Prohibido incluir `bcdedit /set useplatformclock true` (HPET), desactivar `pagefile.sys`, activar `ClearPageFileAtShutdown = 1` o desactivar Windows Defender permanentemente.
- **Protección Ryzen X3D Dual-CCD:** Protege Xbox Game Bar, Game Mode (`amd3dvcache`) y las reglas de *core parking* en planes Equilibrados.
- **Escudo Laptop:** Bloquea la eliminación de `hiberfil.sys`, `IDLEDISABLE = 1` y perfiles extremos en equipos con batería.
- **Limpieza Segura:** Jamás toca `C:\Windows\Prefetch`, `DriverStore`, carpetas personales (`Desktop`, `Documents`, `Downloads`, `OneDrive`, `.ssh`), `Cookies`/`Login Data`/`History` de navegadores, música offline (`Spotify\Storage`) ni cachés de navegadores/apps abiertas.

---

## Compilación Local

Requisitos: Windows 10/11 (x64), Rust MSVC (`stable-x86_64-pc-windows-msvc`), Node.js 20+ y Microsoft Edge WebView2 Runtime.

```powershell
# 1. Dependencias y build del frontend (TypeScript + Vite)
npm --prefix ui ci
npm --prefix ui run build

# 2. Clippy estricto (-D warnings) y suite completa de tests
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Ejecutar en modo desarrollo (Dry-Run seguro por defecto)
cargo run --bin winutility-db

# 4. Compilar binario standalone de producción (custom-protocol + UAC Admin)
cargo build --release --bin winutility-db --features custom-protocol,uac-admin
```

Consultá [docs/TESTING_MATRIX.md](docs/TESTING_MATRIX.md) para el checklist de validación en VM/hardware, [SECURITY.md](SECURITY.md) para política de seguridad y [CONTRIBUTING.md](CONTRIBUTING.md) para contribuir.

---

## Licencia

Doble licencia bajo [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE).
