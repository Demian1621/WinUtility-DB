# Contributing to WinUtility DB

Thank you for your interest in improving **WinUtility DB**!

## Engineering Rules

1. **Single Source of Truth (`manifests/`):** Tweaks, profiles, power plans, cleanup targets, locales, and the App Hub catalog live in `manifests/*.json` and must validate cleanly against `manifests/schemas/*.schema.json`.
2. **Zero Placebos / Anti-Myth Policy:** Never add tweaks that re-enable HPET (`bcdedit /set useplatformclock true`), disable `pagefile.sys`, set `ClearPageFileAtShutdown = 1`, disable Windows Defender permanently, or delete `WebView2 Runtime` / `Prefetch` / `DriverStore`.
3. **Preserve Hardware Protections:** Respect **Ryzen X3D Dual-CCD** (`Xbox Game Bar`, `Game Mode`, core-parking rules), **Laptop Shield** (battery/hibernation rules), and **Intel Arc ASPM**.
4. **No `unwrap()` / `expect()` / `panic!()` Outside Tests:** Production code across all Rust crates must pass `cargo clippy --workspace --all-targets -- -D warnings`.
5. **PowerShell 5.1 Compatibility:** Any edits under `powershell/` must remain compatible with inbox Windows PowerShell 5.1 (no `&&`, no ternary `? :`) and pass `PSScriptAnalyzer -Severity Error`.
6. **Bilingual Parity (`es` / `en`):** Every new UI key added to `manifests/locales/es.json` must also exist in `manifests/locales/en.json` with identical structure.

## Local Verification Checklist

Before opening a Pull Request, verify all checks locally:

```powershell
npm --prefix ui run build
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p winutility-db --features custom-protocol,uac-admin
```

See [AGENTS.md](AGENTS.md) for the complete architecture overview.
