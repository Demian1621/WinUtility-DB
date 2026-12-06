const I18N = {
  en: {
    "page.title": "WinUtility DB — Hardware-Aware Windows 10/11 Precision Optimizer",
    "nav.features": "Modules",
    "nav.safety": "Safety Shield",
    "nav.quickstart": "Quick Start",
    "nav.docs": "Docs",
    "nav.github": "GitHub",
    "hero.pill": "WINDOWS 10 (22H2 / LTSC) · WINDOWS 11 (23H2–25H2+)",
    "hero.title": "Precision Windows Optimization Without Placebos or Blind Scripts.",
    "hero.subtitle": "WinUtility DB probes your real CPU, GPU, ReBAR, SMBIOS RAM, and anti-cheats before tuning anything — powered by an atomic Rust engine with Dry-Run simulation, WAL crash recovery, and 1-click Rollback.",
    "hero.download_btn": "Download Latest Release",
    "hero.cli_btn": "Run via PowerShell",
    "hero.copy": "Copy",
    "hero.copied": "Copied!",
    "hero.verify_note": "Every release asset is SHA-256 verified over TLS 1.2 against SHA256SUMS.txt before execution.",
    "preview.label": "LIVE TELEMETRY & GUARDRAILS",
    "preview.k1": "SILICON PROBE",
    "preview.v1": "Ryzen X3D / Intel Hybrid P+E",
    "preview.s1": "Preserves 3D V-Cache & Thread Director",
    "preview.k2": "APP HUB CATALOG",
    "preview.v2": "305+ Apps · 18 Tiered Packs",
    "preview.s2": "Lite / Base / Full + Riot Vanguard packs",
    "preview.k3": "SAFETY LAYER",
    "preview.v3": "Dry-Run + WAL + Undo",
    "preview.s3": "Atomic snapshots & System Restore Point",
    "preview.k4": "ANTI-CORROSION CLEANUP",
    "preview.v4": "Symlink & Save-Data Immune",
    "preview.s4": "Skips open browsers, saves & Prefetch",
    "metrics.tweaks": "Auditable Tweaks",
    "metrics.profiles": "Hardware-Aware Profiles",
    "metrics.apps": "Verified Packages & 18 Packs",
    "metrics.rollback": "Atomic WAL Rollback",
    "metrics.placebos": "Placebos or Registry Myths",
    "features.title": "Built From Silicon Up — 8 Integrated Engines",
    "features.subtitle": "All desktop features and the pure PowerShell fallback TUI read the exact same validated JSON manifests.",
    "features.f1_t": "Native Hardware Probe",
    "features.f1_d": "Reads exact OS/build (RtlGetVersion), CPUID P/E-Cores & Ryzen X3D V-Cache, DXGI + PCI ReBAR size, SMBIOS RAM channels, battery wear, PCIe MSI, and Vanguard/FACEIT status.",
    "features.f2_t": "10 Master Profiles + Inspector (i)",
    "features.f2_d": "6 progressive tiers (Essential -> Barebone) plus 4 specialized profiles (Laptop/Battery, Creators/Dev, Anti-AI Privacy, Low Spec) with pre-apply diff preview.",
    "features.f3_t": "App Hub: 305+ Apps & 18 Tiered Packs",
    "features.f3_d": "Unified WinGet, Chocolatey & Scoop installer with Lite/Base/Full pack presets, 11 Gamer ecosystem packs (including League/VALORANT Riot Client + Vanguard), and FOSS badges.",
    "features.f4_t": "Safe Deep Cleanup & Debloat",
    "features.f4_d": "Zero-symlink-traversal cleaner, >30-day inactive orphan detector (immune to .exe/.sav/.kdbx), superseded-only OEM driver view, and AppX removal protecting WebView2.",
    "features.f5_t": "Power Engine & Deep Hardware",
    "features.f5_d": "10 calibrated power plans with .pow backup, automatic AC/DC + game switcher, 3-mode MPO control, CPU Boost Mode, PCIe MSI toggles, and OLED idle guardrail.",
    "features.f6_t": "Startup, DNS/DoH & System Repair",
    "features.f6_d": "Reversible Startup Manager (StartupApproved), 1-click DNS/DoH + Nagle switcher, selective WU profiles, GPU driver blocking, DISM/SFC/network repairs, and 14 classic panels.",
    "features.f7_t": "Windows 10/11 ISO Studio",
    "features.f7_d": "Streaming ISO SHA-256 verification, sanitized autounattend.xml generator (TPM/MS Account bypass & privacy OOBE), and offline DISM/oscdimg builder.",
    "features.f8_t": "Dual PowerShell Engine",
    "features.f8_d": "Bootstrap portable binaries with SHA-256 checks or switch to zero-download -NoBinary pure PowerShell TUI, clean.ps1, and power.ps1 CLIs.",
    "safety.title": "Engineering Guardrails & Zero Placebos",
    "safety.subtitle": "Real performance comes from removing bloat safely and matching OS scheduling to your hardware — never from breaking Windows internals.",
    "safety.ok_title": "Always Protected",
    "safety.ok1": "AMD Ryzen X3D Dual-CCD: keeps Xbox Game Bar & Game Mode intact",
    "safety.ok2": "Laptop Shield: blocks hiberfil.sys deletion & extreme desktop throttling",
    "safety.ok3": "Immutable Edge WebView2, Microsoft Store, Defender & Windows Terminal",
    "safety.ok4": "Prefetch, DriverStore, Cookies/Passwords/History & Offline Spotify Storage",
    "safety.ok5": "Atomic JSON snapshots & WAL crash recovery in %ProgramData%\\WinUtilityDB\\backups",
    "safety.ban_title": "Strictly Banned Placebos",
    "safety.ban1": "Forced HPET timer (bcdedit /set useplatformclock true)",
    "safety.ban2": "Disabling Windows Virtual Memory (pagefile.sys = 0)",
    "safety.ban3": "Slow boot wipes (ClearPageFileAtShutdown = 1)",
    "safety.ban4": "Permanent Microsoft Defender deactivation",
    "safety.ban5": "Auto-wiping GPU shader caches on gaming profiles",
    "qs.title": "Choose Your Workflow",
    "qs.subtitle": "Start safely in Dry-Run simulation before applying any change live.",
    "qs.tab_ps": "PowerShell Dual Launcher",
    "qs.tab_src": "Build From Source (Rust)",
    "footer.copy": "Open-source under MIT / Apache-2.0 License",
    "footer.sec": "Security"
  },
  es: {
    "page.title": "WinUtility DB — Optimizador de Precisión para Windows 10/11",
    "nav.features": "Módulos",
    "nav.safety": "Escudos de Seguridad",
    "nav.quickstart": "Inicio Rápido",
    "nav.docs": "Documentación",
    "nav.github": "GitHub",
    "hero.pill": "WINDOWS 10 (22H2 / LTSC) · WINDOWS 11 (23H2–25H2+)",
    "hero.title": "Optimización de Precisión para Windows, Sin Placebos ni Scripts a Ciegas.",
    "hero.subtitle": "WinUtility DB detecta tu CPU, GPU, ReBAR, RAM SMBIOS y anti-cheats reales antes de tocar el sistema — impulsado por un núcleo en Rust con modo Dry-Run, recuperación WAL y Rollback en 1 clic.",
    "hero.download_btn": "Descargar Última Versión",
    "hero.cli_btn": "Ejecutar vía PowerShell",
    "hero.copy": "Copiar",
    "hero.copied": "¡Copiado!",
    "hero.verify_note": "Cada descarga verifica su checksum SHA-256 sobre TLS 1.2 contra SHA256SUMS.txt antes de ejecutarse.",
    "preview.label": "TELEMETRÍA REAL Y GUARDRAILS",
    "preview.k1": "DETECCIÓN DE SILICIO",
    "preview.v1": "Ryzen X3D / Intel Híbrido P+E",
    "preview.s1": "Protege 3D V-Cache y Thread Director",
    "preview.k2": "CATÁLOGO APP HUB",
    "preview.v2": "305+ Apps · 18 Packs por Niveles",
    "preview.s2": "Lite / Base / Full + packs Riot Vanguard",
    "preview.k3": "CAPA DE SEGURIDAD",
    "preview.v3": "Dry-Run + WAL + Undo",
    "preview.s3": "Snapshots atómicos y Punto de Restauración",
    "preview.k4": "LIMPIEZA ANTI-CORRUPCIÓN",
    "preview.v4": "Inmune a Symlinks y Partidas",
    "preview.s4": "Omite navegadores abiertos, saves y Prefetch",
    "metrics.tweaks": "Tweaks Auditables",
    "metrics.profiles": "Perfiles por Hardware",
    "metrics.apps": "Apps Verificadas y 18 Packs",
    "metrics.rollback": "Rollback Atómico WAL",
    "metrics.placebos": "Placebos o Mitos de Registro",
    "features.title": "Construido Desde el Hardware — 8 Motores Integrados",
    "features.subtitle": "Tanto la app de escritorio como la TUI en PowerShell puro consumen exactamente los mismos manifiestos JSON validados.",
    "features.f1_t": "Hardware Probe Nativo",
    "features.f1_d": "Lee versión exacta de Windows (RtlGetVersion), P/E-Cores y Ryzen X3D, DXGI + tamaño de ReBAR, RAM SMBIOS, desgaste de batería, MSI PCIe y anti-cheats Vanguard/FACEIT.",
    "features.f2_t": "10 Perfiles Maestros + Inspector (i)",
    "features.f2_d": "6 niveles progresivos (Necesario -> Extrema) más 4 especializados (Laptop/Batería, Creadores/Dev, Privacidad Anti-IA, Bajos Recursos) con vista previa de cambios.",
    "features.f3_t": "App Hub: 305+ Apps y 18 Packs",
    "features.f3_d": "Gestor unificado WinGet, Chocolatey y Scoop con packs Lite/Base/Full, 11 ecosistemas Gamer (incluye LoL/VALORANT con Riot Client + Vanguard) y filtros FOSS.",
    "features.f4_t": "Limpieza Profunda & Debloat Seguros",
    "features.f4_d": "Escáner anti-symlinks, detector de huérfanos antiguos (>30 días sin .exe/.sav/.kdbx), drivers OEM solo duplicados y desinstalación AppX protegiendo WebView2.",
    "features.f5_t": "Motor de Energía y Hardware Profundo",
    "features.f5_d": "10 planes calibrados con backup .pow, Auto-Switch AC/DC y juegos, MPO en 3 modos, CPU Boost Mode, PCIe MSI y guardrail OLED anti-burn-in.",
    "features.f6_t": "Inicio, DNS/DoH y Reparaciones",
    "features.f6_d": "Gestor de Inicio reversible (StartupApproved), DNS/DoH + Nagle en 1 clic, pausas de Windows Update, bloqueo de drivers GPU, reparaciones DISM/SFC/red y 14 paneles clásicos.",
    "features.f7_t": "ISO Studio Windows 10/11",
    "features.f7_d": "Verificación SHA-256 en streaming, generador saneado de autounattend.xml (bypass TPM/cuenta MS y privacidad OOBE) y pipeline offline DISM/oscdimg.",
    "features.f8_t": "Motor Dual en PowerShell",
    "features.f8_d": "Descarga segura verificada por SHA-256 o ejecución sin binarios (-NoBinary) mediante TUI pura PowerShell, clean.ps1 y power.ps1.",
    "safety.title": "Guardrails de Ingeniería y Cero Placebos",
    "safety.subtitle": "El rendimiento real nace de limpiar bloatware de forma segura y respetar la topología del hardware, nunca de romper Windows.",
    "safety.ok_title": "Siempre Protegido",
    "safety.ok1": "AMD Ryzen X3D Dual-CCD: mantiene intactos Xbox Game Bar y Game Mode",
    "safety.ok2": "Escudo Laptop: bloquea borrar hiberfil.sys y planes extremos de escritorio",
    "safety.ok3": "Edge WebView2, Microsoft Store, Windows Defender y Terminal inmutables",
    "safety.ok4": "Prefetch, DriverStore, Cookies/Contraseñas/Historial y Spotify Storage offline",
    "safety.ok5": "Snapshots JSON atómicos y recuperación WAL en %ProgramData%\\WinUtilityDB\\backups",
    "safety.ban_title": "Placebos Estrictamente Prohibidos",
    "safety.ban1": "Forzar reloj HPET (bcdedit /set useplatformclock true)",
    "safety.ban2": "Desactivar memoria virtual de Windows (pagefile.sys = 0)",
    "safety.ban3": "Borrado lento al apagar (ClearPageFileAtShutdown = 1)",
    "safety.ban4": "Desactivar Windows Defender de forma permanente",
    "safety.ban5": "Borrar cachés de shaders GPU automáticamente en perfiles gaming",
    "qs.title": "Elegí Tu Flujo de Trabajo",
    "qs.subtitle": "Comenzá en simulación Dry-Run antes de aplicar cualquier cambio real.",
    "qs.tab_ps": "Lanzador Dual PowerShell",
    "qs.tab_src": "Compilar Desde Fuente (Rust)",
    "footer.copy": "Código abierto bajo licencia MIT / Apache-2.0",
    "footer.sec": "Seguridad"
  }
};

function setLanguage(lang) {
  const safeLang = lang === "es" ? "es" : "en";
  const dict = I18N[safeLang];
  document.documentElement.lang = safeLang;
  document.title = dict["page.title"];
  localStorage.setItem("winutility_db_site_lang", safeLang);

  for (const el of document.querySelectorAll("[data-i18n]")) {
    const key = el.getAttribute("data-i18n");
    if (key && dict[key]) {
      el.textContent = dict[key];
    }
  }
  for (const btn of document.querySelectorAll("[data-lang-btn]")) {
    btn.classList.toggle("active", btn.getAttribute("data-lang-btn") === safeLang);
  }
}

document.addEventListener("DOMContentLoaded", () => {
  const saved = localStorage.getItem("winutility_db_site_lang");
  const browserLang = (navigator.language || "en").toLowerCase().startsWith("es") ? "es" : "en";
  setLanguage(saved || browserLang);

  for (const btn of document.querySelectorAll("[data-lang-btn]")) {
    btn.addEventListener("click", () => setLanguage(btn.getAttribute("data-lang-btn")));
  }

  for (const tbtn of document.querySelectorAll(".tab-btn")) {
    tbtn.addEventListener("click", () => {
      const target = tbtn.getAttribute("data-tab");
      document.querySelectorAll(".tab-btn").forEach((b) => b.classList.toggle("active", b === tbtn));
      document.querySelectorAll(".tab-panel").forEach((p) => p.classList.toggle("active", p.id === `tab-${target}`));
    });
  }

  const copyBtn = document.getElementById("copy-cmd-btn");
  const cmdEl = document.getElementById("ps-cmd");
  if (copyBtn && cmdEl) {
    copyBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(cmdEl.textContent || "");
        const lang = document.documentElement.lang === "es" ? "es" : "en";
        copyBtn.textContent = I18N[lang]["hero.copied"];
        setTimeout(() => {
          const curLang = document.documentElement.lang === "es" ? "es" : "en";
          copyBtn.textContent = I18N[curLang]["hero.copy"];
        }, 1800);
      } catch {}
    });
  }
});
