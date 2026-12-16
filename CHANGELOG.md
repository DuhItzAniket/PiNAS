# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [SemVer](https://semver.org/).

## [Unreleased]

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
