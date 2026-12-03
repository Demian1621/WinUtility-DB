# WinUtility DB — Project Guidelines (`AGENTS.md`)

## Stack
- **Workspace Rust (MSVC):** `stable-x86_64-pc-windows-msvc` (`rust-toolchain.toml`)
- **Backend Desktop:** Tauri v2 (`2.13`) + `hardware-probe` + `core-engine`
- **Frontend:** React 19 + TypeScript + Vite 8 + Tailwind CSS v4 + `motion` (`motion/react`) + `lucide-react`
- **Manifiestos compartidos:** `manifests/` (Única Fuente de Verdad para Rust y futuro PowerShell `irm | iex`)

## Layout del Monorepo
- `crates/hardware-probe/` — Detección nativa de OS (`RtlGetVersion`), CPU (`raw-cpuid` + topología), GPU (`DXGI` + PCI `AllocConfig` ReBAR), RAM (SMBIOS Type 17), Chasis/Batería (SMBIOS Type 3 + WMI + `GetSystemPowerStatus`), PCIe MSI y Seguridad/Anti-Cheats.
- `crates/core-engine/` — Carga de manifiestos, evaluador de compatibilidad/estado vivo, motor transaccional (`DryRun` / `Live`) con WAL (`wal.rs`) y RAII Win32 (`win32_raii.rs`), motor de energía (`power_engine.rs`), hardware profundo, mantenimiento, Windows Update, Snapshots JSON y Rollback en 1 clic (con migración no destructiva desde `%ProgramData%\WinForge\backups`).
- `crates/cleanup-engine/` — Escáner seguro anti-symlinks (`file_ops.rs`), guardrails de rutas sagradas (`guardrails.rs`), debloat AppX (`debloat.rs`), huérfanos/DISM (`orphans.rs`) y restauración RAII de servicios (`service_guard.rs`).
- `crates/package-hub/` — Gestor unificado App Hub (WinGet, Chocolatey, Scoop), detección exacta de instaladas, 7 Packs e iconos offline.
- `crates/iso-studio/` — Verificación SHA-256 de ISOs Win10/Win11, generador `autounattend.xml` y pipeline DISM/oscdimg.
- `manifests/` — `tweaks.json`, `profiles.json`, `apps.json`, `cleanup_targets.json`, `power_plans.json`, `schemas/*.schema.json`, `locales/es.json`, `locales/en.json`.
- `powershell/` — `bootstrap.ps1` (`irm | iex` con verificación SHA-256), `fallback-tui.ps1` (TUI pura PowerShell 5.1+ leyendo `manifests/`), `clean.ps1` y `power.ps1`.
- `src-tauri/` — Aplicación Tauri v2 modularizada (`state.rs`, `commands/{core_cmds,app_hub,hardware,system,iso,cleanup}.rs`), pre-flight WebView2, worker Auto-Switch e IPC versionado.
- `ui/` — Interfaz *Obsidian Precision* bilingüe (ES/EN) con fuentes offline WOFF2, CSP estricto, 9 secciones completas y Panel Inspector `(i)`.
- `.github/workflows/` — `ci.yml` y `release.yml` (compilación reproducible + `SHA256SUMS.txt` + `deny.toml`).
- `docs/TESTING_MATRIX.md` — Checklist de validación manual en VM y hardware real.

## Reglas Técnicas No Negociables
1. **Dry-Run por defecto en dev:** Ningún test ni ejecución en desarrollo debe mutar el registro o servicios reales del usuario (`ExecutionMode::DryRun` / `InMemoryMockBackend`).
2. **Cero Placebos / Mitos:** Prohibido incluir `bcdedit /set useplatformclock true` (HPET), desactivar `pagefile.sys`, `ClearPageFileAtShutdown = 1` o desactivar Windows Defender permanentemente.
3. **Protección WebView2 y Ryzen X3D:** Nunca eliminar `Microsoft.MicrosoftEdgeWebView2Runtime`. En Ryzen X3D Dual-CCD proteger Xbox Game Bar y Game Mode (`amd3dvcache`). En Laptops activar Escudo Laptop (bloquear `Ultimate Performance` y `powercfg -h off`).

## Verificación
```powershell
cargo test --workspace
cargo test -p hardware-probe probe_system_smoke -- --nocapture
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix ui run build
cargo build --bin winutility-db
cargo check -p winutility-db --features uac-admin
```

## Estado de Fases
| Fase | Descripción | Estado |
| :--- | :--- | :--- |
| Fase 1 + 2 (Etapa 1 Vertical) | Cimientos `hardware-probe`, `core-engine` (Snapshot/Rollback), Manifiestos, Shell Tauri v2 y UI *Obsidian Precision* (10 Perfiles, 7 sub-pestañas de Tweaks, Hardware, Rollback, Hover Tooltips, Backup opcional) | 🟡 EN CURSO |
| Fase 3 | App Hub (`package-hub`: WinGet/Choco/Scoop + Packs + FOSS), Hardware Profundo (MPO 3 modos, Boost Mode, PCIe MSI, Batería WMI, Gráficos Híbridos), Configuración/Reparación (SFC/DISM, Shaders GPU, 14 Paneles) y Control de Windows Update | 🟡 EN CURSO |
| Fase 4 | ISO Studio (`iso-studio` Win10/Win11 + `autounattend.xml`) y Lanzador PowerShell Dual (`bootstrap.ps1` + `fallback-tui.ps1`) | 🟡 EN CURSO |
| Fase 5 | Workflows CI/CD (`.github/workflows/`) y Matriz de Pruebas (`docs/TESTING_MATRIX.md`) — pendiente validación manual del usuario en VM y hardware real | 🟡 EN CURSO |
