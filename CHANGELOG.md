# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [SemVer](https://semver.org/).

## [Unreleased]
### Added
- **Phase 0: Foundations (GUI shell & mobile init)**
  - `apps/pinas-app`: Tauri 2 + Leptos (CSR/WASM via Trunk) shell with light/dark theme, responsive sidebar/bottom navigation, and app icons across desktop and mobile
  - Typed IPC payloads in `pinas-protocol` (`AppInfo`, `BoardSummary`, `RecipeSummary`, `DeviceSummary`) and conversion helpers in `pinas-core`
  - Pages wired to `pinas-core` via typed Tauri commands: Devices (demo data), Recipes (live board compatibility picker), Boards (capability matrix), About
  - Android Studio project generated via `cargo tauri android init` (`apps/pinas-app/src-tauri/gen/android`)
  - CI workflows: `app.yml` (Desktop Win/macOS/Linux builds, Android debug APK, iOS simulator check) and `cargo-deny` supply-chain/license checks (`deny.toml`)
  - Guide: `docs/guides/zeroclaw-terminal.md` for running and testing ZeroClaw from the terminal

## [0.0.1] - 2026-12-16 (Planning)
### Added
- Project vision, README, and topics
- Architecture document with system, component, sequence, state, and ER diagrams
- Phased implementation plan (Phases 0–8) with exit criteria and risk register
- ADRs: UI stack (Tauri 2 + Leptos), agentless SSH (`russh`), ZeroClaw via ACP
- Recipe specification + built-in recipes: `usb-gadget-ethernet`, `wifi-access-point`, `zeroclaw-install` (validated on Pi Zero 2 W / Pi OS Trixie)
- Board capability database (14 board families)
- Rust workspace skeleton: `pinas-protocol`, `pinas-boards`, `pinas-recipes`, `pinas-store`, `pinas-ssh`, `pinas-discovery`, `pinas-agent`, `pinas-flash`, `pinas-core`, `pinas-cli`
- CI: fmt, clippy, tests on Windows/macOS/Linux, WASM check, Android/iOS compile checks, recipe shellcheck
