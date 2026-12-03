## Summary

Describe what changed and why.

## Checklist

- [ ] `npm --prefix ui run build` passes with 0 TypeScript errors and 0 bundle-size warnings
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly
- [ ] `cargo test --workspace` passes cleanly
- [ ] Locale parity verified (`manifests/locales/es.json` == `manifests/locales/en.json`)
- [ ] Zero placebo/myth tweaks added and all Ryzen X3D / Laptop Shield / WebView2 guardrails remain intact
