# pinas-app (Tauri 2 + Leptos)

The PiNAS GUI for Windows, macOS, Linux, Android and iOS. **Scaffolded in Phase 0** ([plan, tasks 0.5–0.6](../../docs/IMPLEMENTATION_PLAN.md#phase-0-foundations)).

Planned layout:

```
apps/pinas-app/
├── Cargo.toml          # Leptos frontend crate (wasm32, built by Trunk)
├── index.html
├── Trunk.toml
├── src/                # Leptos components & pages (uses pinas-protocol types)
│   ├── pages/          # devices, onboarding, dashboard, network, storage, system, files, terminal, agent, recipes
│   └── components/     # design system: cards, forms (JSON-Schema driven), charts, terminal (xterm.js)
└── src-tauri/          # Tauri backend: commands/events → pinas-core
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/
    └── src/
```

Prerequisites (to be finalized in Phase 0): Rust stable, `trunk`, `tauri-cli` 2.x, platform WebView (WebView2 on Windows), Android SDK/NDK for Android, Xcode for iOS.
