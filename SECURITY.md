# Security Policy

## Reporting a Vulnerability

If you discover a security issue in **WinUtility DB** (for example: path-traversal or symlink bypass in `cleanup-engine`, command/XML injection in `iso-studio` or `package-hub`, unsafe Win32 elevation handling, or SHA-256 verification bypasses in `powershell/bootstrap.ps1`), please **do not open a public issue** with an active exploit payload.

Instead, report it privately via **GitHub Security Advisories** (`Security` tab -> `Report a vulnerability`) or contact the maintainer through GitHub (`@Demian1621`) with:

- Component or file affected
- Reproduction steps (ideally under `DryRun` or unit test mock)
- Potential impact and suggested mitigation (if known)

## Built-In Security Guarantees

1. **Verifiable Releases:** Release binaries (`winutility-db-x86_64-windows.exe`) and standalone PowerShell scripts are published with `SHA256SUMS.txt` checksums verified over TLS 1.2+ before execution.
2. **Dry-Run First:** Development runs default to `ExecutionMode::DryRun` / `InMemoryMockBackend` and all standalone PowerShell CLIs default to simulation unless `-Apply` is passed explicitly.
3. **Anti-Symlink & Sacred-Path Guardrails:** `cleanup-engine` validates root paths with canonicalization, rejects `..` traversal, rejects NTFS junctions/symlinks (`FILE_ATTRIBUTE_REPARSE_POINT`), and protects OS roots, user folders, browser credentials, and active app directories.
4. **No Rust Panics in Production:** All 6 workspace crates enforce `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]`.
