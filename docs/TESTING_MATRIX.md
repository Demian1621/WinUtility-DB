# WinUtility DB — Matriz de Pruebas en VM y Hardware Real (Fase 5)

Esta guía resume las validaciones manuales recomendadas en entornos reales/VM antes de marcar un release como producción.

## 1. Matriz de Sistemas Operativos (VM)
- [ ] **Windows 10 22H2 / IoT LTSC 2021 (`19044`):** verificar que los tweaks exclusivos de Win11 (`end_task_taskbar`, `classic_context_menu_win11`, `windows_recall_disable`) queden marcados como `Otro SO`.
- [ ] **Windows 11 23H2 (`22631`) / 24H2 (`26100`):** verificar aplicación de políticas de Copilot/Recall, Menú Contextual Clásico y End Task en barra.
- [ ] **Windows Home vs Pro:** verificar perfil *Solo Seguridad + Bloqueo de Drivers GPU* en la pestaña **Actualizaciones**.

## 2. Matriz de Hardware Real
- [ ] **Intel Híbrido (P-Cores + E-Cores):** confirmar badge `Intel Thread Director Preservado` y conteo exacto de P/E cores en Dashboard.
- [ ] **AMD Ryzen X3D Dual-CCD (7900X3D/7950X3D/9950X3D):** confirmar badge `Protección Ryzen X3D Activa` y que Game Mode / Game Bar permanezcan intactos.
- [ ] **Laptop con Batería:** confirmar `Escudo Laptop Activo`, bloqueo automático de `disable_hibernation` y `power_throttling_off`, lectura WMI de desgaste de batería y variante *Gaming Laptop*.
- [ ] **GPUs NVIDIA / AMD Radeon / Intel Arc:**
  - NVIDIA: telemetría desactivada manteniendo `NVDisplay`, selector MPO y MSI Mode.
  - AMD: `EnableUlps = 0` sobre la subclave real + bloqueo de drivers GPU en Windows Update.
  - Intel iGPU/Arc: bitmask `0x10` en `FeatureTestControl` (DPST) sobre subclave Intel real.

## 3. Flujo de Seguridad, Rollback e ISO Studio
- [ ] **Backup opcional y Rollback Global:** aplicar un perfil con Snapshot JSON (y opcionalmente Punto de Restauración), luego usar **Revertir cambios** en la barra superior y confirmar restauración exacta de valores previos.
- [ ] **Saltear copia:** aplicar con *Saltear copias y aplicar* y verificar el aviso explícito de no-reversibilidad.
- [ ] **ISO Studio:** verificar hash SHA-256 de una ISO oficial, exportar `autounattend.xml` y probar instalación limpia en VM (cuenta local sin internet, bypass TPM/RAM si aplica, WebView2 presente al iniciar WinUtility DB).
- [ ] **PowerShell Dual:** probar `powershell\bootstrap.ps1 -NoBinary -DryRun` y `powershell\fallback-tui.ps1 -Profile standard -DryRun`.
