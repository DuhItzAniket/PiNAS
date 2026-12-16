# ADR-0001: UI stack = Tauri 2 + Leptos

- **Status:** Accepted (planning)
- **Date:** 2026-12-16

## Context
PiNAS must run on Windows, macOS, Linux, Android, and iOS, written in Rust. The UI needs rich components: wizards, forms generated from JSON Schema, live charts, a full VT100 terminal, file browser, and a streaming chat view.

## Options considered

| Option | Desktop | Mobile | Pure Rust UI | Ecosystem | Terminal widget |
|---|---|---|---|---|---|
| **Tauri 2 + Leptos** | ✅ | ✅ (Android, iOS, stable) | ✅ (Leptos → WASM) | Large plugin set (updater, store, dialog, barcode, biometric, deep-link) | xterm.js (mature) |
| Dioxus | ✅ | ✅ | ✅ | Smaller plugin set; mobile APIs less mature | Needs interop or custom |
| Slint | ✅ | Android ✅, iOS maturing | ✅ (`.slint` DSL) | Smaller; great for embedded | Would need a custom terminal |
| egui / iced | ✅ | Partial / experimental | ✅ | Immediate-mode or retained, but limited mobile | Custom |
| Flutter + Rust bridge | ✅ | ✅ | ❌ (Dart UI) | Huge | Available |

## Decision
Use **Tauri 2** as the application shell and **Leptos (client-side rendered, built with Trunk)** for the UI.

## Consequences
- ➕ One project produces all five targets. Tauri's mobile support and plugins cover keychain-adjacent storage, deep links, QR scanning, and updates.
- ➕ UI and backend share types through `pinas-protocol` (compiled to WASM), so IPC is type-safe.
- ➕ Web tech in the WebView gives access to xterm.js and mature CSS layout.
- ➖ WebView differences (WebView2, WKWebView, WebKitGTK, Android WebView) need cross-platform testing.
- ➖ A small amount of JS interop (xterm.js) is unavoidable.
- 🔁 **Fallback:** if Tauri mobile blocks us, the presentation layer can move to Dioxus. The core crates are UI-agnostic by design ([dependency rules](../ARCHITECTURE.md#5-crate-map--dependency-rules)).
