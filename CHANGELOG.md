# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [SemVer](https://semver.org/).

## [Unreleased]
### Changed
- Switched project license from `MIT OR Apache-2.0` to **Apache-2.0** (`LICENSE`).
### Added
- **Pluggable AI Agent Architecture (ADR-0004)**
  - `docs/adr/0004-pluggable-agent-backends.md`, updated `docs/adr/0003-zeroclaw-acp.md`, `docs/ARCHITECTURE.md`, `docs/IMPLEMENTATION_PLAN.md` (Phase 4 → Pluggable AI Agents), and `README.md`
  - `pinas-protocol`: `AgentTransportKind`, `AgentPreset`, `AgentProfile`
  - `pinas-agent`: built-in preset registry (`zeroclaw`, `generic-acp`, `ollama`, `openai-compatible`, `custom-cli`)
  - `pinas-cli`: `pinas agents` subcommand
  - `apps/pinas-app`: top-level **Agents** page showcasing all pluggable presets
- **Phase 2: Control**
  - `pinas-protocol`: telemetry, throttle flags, systemd services, `apt` packages/recommended apps, SFTP `FileEntry`, `LogQuery`, `BootConfig`/`BootToggle`, `SystemSettings`, `PowerAction`
  - `pinas-ssh`: SFTP helpers (`sftp_list_dir`, `sftp_mkdir`, `sftp_rename`, `sftp_remove`, `sftp_read_bytes`, `sftp_write_bytes`)
  - `pinas-core`: `control` module (POSIX telemetry script, `vcgencmd get_throttled` decoder, `systemctl`, `apt`, `journalctl`, `config.txt` structured toggles + backups, strict input validators) and `PiNasCore` Phase 2 methods (including reboot/shutdown + reconnect polling and `chpasswd` with secret redaction & vault sync)
  - `pinas-cli`: `telemetry`, `services`, `service`, `logs`, `power`, and `files` subcommands
  - `apps/pinas-app`: Device Detail tabs for **Dashboard** (SVG sparklines, throttle warnings, 3s auto-refresh, power actions, inventory & endpoints), **Services**, **Packages**, **Files** (SFTP browser, text editor, upload/download), **Logs** (`journalctl`), and **System** (`config.txt` toggles/raw editor/backups + hostname/timezone/Wi-Fi country/password)
- **Phase 1: Connect (desktop MVP + CLI)**
  - `pinas-store`: SQLite v1 persistence (`devices`, `endpoints`, `credentials`, `host_keys`, `audit_events`) with `jiff` timestamps and desktop `OsKeyringVault` (`keyring`, zero secrets in SQLite)
  - `pinas-ssh`: pure-Rust `russh` + `russh-sftp` transport (`ring` crypto only), TOFU host-key probing, Ed25519 key generation & `authorized_keys` bootstrap, non-PTY `sudo -S` script upload/execution, interactive PTY shell, and in-process `russh::server` integration tests
  - `pinas-discovery`: concurrent USB gadget (`10.55.0.1` / `10.55.1.1`), hotspot (`192.168.4.1`), mDNS (`_ssh._tcp`, `_workstation._tcp`), hostname, and optional `/24` subnet discovery
  - `pinas-core`: `PiNasCore` manager, multi-endpoint `SessionPool` with automatic failover, POSIX hardware/OS inventory collector, and `SecretRedactor` scrubbing logs and audit records
  - `pinas-cli`: headless `discover`, `add`, `list`, `add-endpoint`, `connect`, `exec [--sudo]`, `shell`, and `remove` subcommands (verified live on Pi Zero 2 W)
  - `apps/pinas-app`: real Devices dashboard, 4-step Add-Device Onboarding Wizard, Device Detail (Overview, Recipes, Activity audit log), vendored `xterm.js` + `addon-fit` PTY terminal, and a redesigned GitHub banner (`docs/assets/banner.png`) and README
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
