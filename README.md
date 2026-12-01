# WinUtility DB (WinForge)

Optimizador avanzado y auditable para **Windows 10 (22H2 / LTSC)** y **Windows 11 (23H2 / 24H2 / 25H2+)** construido en **Rust + Tauri v2 + React 19**, con manifiestos JSON compartidos con un lanzador dual en PowerShell.

## Características Principales
- **Detección Real de Hardware (`hardware-probe`):** OS/Build exacto (`RtlGetVersion`), CPU (Intel P/E-Cores, AMD Ryzen X3D), GPU/iGPU (`DXGI`), RAM (SMBIOS Type 17), Chasis/Batería (`Escudo Laptop`), PCIe MSI y detección de anti-cheats (Vanguard/FACEIT).
- **10 Perfiles Maestros + Panel Inspector `(i)`:** 6 perfiles progresivos (*Necesario* → *Extrema*) y 4 especializados (*Laptop/Batería*, *Creadores/Dev*, *Privacidad Anti-IA*, *Bajos Recursos*), con tooltips de advertencia al pasar el mouse.
- **Seguridad y Rollback (`core-engine`):** Modo **Dry-Run** por defecto en desarrollo, copia de seguridad previa opcional (Punto de Restauración de Windows *Recomendada* + Snapshot JSON de WinForge) y botón global **Revertir cambios** en 1 clic.
- **App Hub (`package-hub`):** Gestor unificado para **WinGet / Chocolatey / Scoop** con 5 Packs, filtro FOSS y detección de instaladas.
- **Hardware Profundo, Reparaciones y Windows Update:** MPO de 3 modos, CPU Boost Mode, MSI Mode PCIe, salud de batería WMI, limpiador de caché de shaders GPU, 7 reparaciones SFC/DISM, 14 paneles legados y bloqueo estricto de drivers GPU en Windows Update.
- **ISO Studio (`iso-studio`):** Verificación SHA-256 en streaming, generador de `autounattend.xml` (Win10/Win11) y pipeline DISM/oscdimg (protegiendo siempre `Edge WebView2 Runtime` y `Xbox Game Bar`).
- **Modo Dual PowerShell (`powershell/`):**
  ```powershell
  irm https://raw.githubusercontent.com/Demian1621/WinUtility-DB/main/powershell/bootstrap.ps1 | iex
  ```

## Desarrollo Local (Modo Dry-Run Seguro)
```powershell
npm --prefix ui install
npm --prefix ui run build
cargo test --workspace
cargo run --bin winforge
```

> Para compilar el ejecutable con elevación UAC de producción:
> `cargo build --release --bin winforge --features uac-admin`

## Validación y Matriz de Pruebas
Consultar [docs/TESTING_MATRIX.md](docs/TESTING_MATRIX.md) para el checklist en VM y hardware real.

## Licencia
Dual-licensed bajo [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE).
