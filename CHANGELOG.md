# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [SemVer](https://semver.org/).

## [Unreleased]
### Changed
- Switched project license from `MIT OR Apache-2.0` to **Apache-2.0** (`LICENSE`).
### Added
- **Phase 8: 1.0 Hardening (local draft — awaiting review)**
  - Security: removed a temporary test password literal from `redact.rs`, added hostile/malformed/tampered-input tests across `control`, `storage`, `network`, and `pairing` parsers, and documented the threat model in `docs/SECURITY.md`
  - CI & Release: fixed experimental iOS simulator Rosetta 2 Homebrew failure in `.github/workflows/app.yml` (`arch -arm64 brew install xcodegen libimobiledevice`), added draft-only `.github/workflows/release.yml` with `SHA256SUMS.txt` and optional signing secret hooks, and wrote `docs/RELEASING.md`
  - UX, Accessibility & i18n: fixed Device Detail header status-pill lag on auto-reconnect, collapsed `Agents`/`Recipes`/`Boards` into a single expandable **Catalog** page (3 desktop tabs / 2 mobile tabs, removing dead mobile Flash tab), collapsed Dashboard inventory by default with skeleton shimmer loaders, added 60fps transitions/micro-interactions (`cubic-bezier`, press scale, animated progress bars, live status dot pulse, smooth drawer/view entrances), added toggleable procedural Web Audio sound effects (`public/vendor/pinas-sfx.js`, `src/sound.rs`), added `:focus-visible` outlines, `prefers-reduced-motion`, ARIA roles, `?`/`Escape` shortcuts for **Help**, and **10-language international i18n** (`English`, `Español`, `Français`, `Deutsch`, `Português`, `हिन्दी`, `中文`, `日本語`, `한국어`, `العربية` with RTL support & OS locale auto-detection)
  - Docs: added `book.toml`, `docs/SUMMARY.md`, task-based guides (`usb-cable-access.md`, `make-a-nas.md`, `chat-with-your-pi.md`), hardware sign-off table in `docs/BOARD_SUPPORT.md`, and `docs/RELEASE_NOTES_v1.0.0-draft.md`
- **Phase 7: Mobile**
  - `pinas-store`: AES-256-GCM `EncryptedFileVault` (atomic `0600` writes, `PNV1` envelope, zero plaintext keys on flash) and iOS `IosKeychainVault` (`apple-native-keyring-store/protected`)
  - Android native integration (`MainActivity.kt` & `AndroidManifest.xml`): **Android Keystore** wrapping key (`pinas_vault_master_v1`), `WifiManager.MulticastLock` for mDNS, edge-to-edge light/dark status-bar & nav-bar icon contrast sync, and `WifiNetworkSuggestion` hotspot onboarding helper
  - `pinas-discovery`: prefers resolved IPv4 addresses over `.local` hostnames for Android mDNS compatibility
  - Encrypted short-lived QR pairing (`pinas-pair://v1/...`, AES-256-GCM + PBKDF2-HMAC-SHA256 100k iterations, 6-digit PIN, 5-min TTL): `pinas-core::pairing`, CLI (`pair-export`, `pair-import`), Tauri commands (`export_pairing`, `import_pairing`), and GUI Pair modal/import UI
  - Mobile UX: expanded touch terminal keyboard bar (`Ctrl+C`, `Ctrl+D`, `Tab`, `Esc`, arrows, `|`, `/`, `~`), background-paused telemetry polling (`visibilitychange`), `Info.ios.plist` (`NSLocalNetworkUsageDescription`, `NSBonjourServices`), and `docs/MOBILE.md`
- **UI Remodel**
  - Monochrome stroke SVG icons (`src/icons.rs`), context-aware Help & About slide-over drawer (`src/help.rs`), flat zinc/carbon design tokens, and streamlined mobile top bar + 5-tab bottom nav
- **Phase 6: Flash & Provisioning**
  - `pinas-flash`: official Raspberry Pi OS catalog fetcher (`rustls` + `ring`) with offline fallback, cross-platform removable-disk enumeration + hard non-removable write guard, cloud-init NoCloud generator (`meta-data`, `user-data`, `network-config`, `config.txt` USB gadget), and pure-Rust `.xz` (`lzma-rs`) + SHA-256 (`ring`) raw writer
  - `pinas-core::flash_ops`, CLI (`flash-catalog`, `flash-disks`, `flash-preconfig`), and GUI **Flash SD** page wired from Add-Device Wizard Step 2
  - Fixed Android SQLite persistence in `apps/pinas-app/src-tauri/src/lib.rs` using `app.path().app_data_dir()`
- **Phase 5: NAS & Storage**
  - Built-in recipes: `recipes/samba-share` (Samba + `wsdd2` discovery + macOS Time Machine `vfs_fruit`) and `recipes/nfs-export`
  - `pinas-core::storage`: `lsblk -J -b` parser (`mmcblk0` & OS mounts marked protected), strict block-path/mountpoint/UUID/share validators, guarded `format_disk` (live serial + size + typed confirmation), persistent `nofail` UUID mounts, SMART health (`smartctl -j`), and Samba share removal
  - `pinas-cli`: `storage`, `smart`, `mount`, and `unmount` subcommands
  - `apps/pinas-app`: **Storage** tab in Device Detail (protected system disk badges, guarded Format Drive drawer, Mount/Unmount controls, SMART check, Samba/Time Machine share creation with `\\host\share` / `smb://host/share` paths, NFS exports)
- **Phase 4: Pluggable AI Agents Runtime & Unified Chat UI**
  - `pinas-store`: SQLite schema v2 (`agent_profiles` table with zero secret columns; API keys stored strictly in `SecretVault`)
  - `pinas-ssh`: non-PTY line-delimited `spawn_stdio` and `open_direct_tcpip` SSH tunnel streams
  - `pinas-agent`: async ACP JSON-RPC 2.0 helpers (`acp.rs`, verified live against ZeroClaw 0.9.1) and pure-Rust OpenAI-compatible HTTP/1.1 + `rustls` (`ring`) client (`openai.rs`) working over direct TCP, TLS, or SSH `direct-tcpip` tunnels
  - `pinas-core`: `agents` module (`list_agent_profiles`, `save_agent_profile`, `delete_agent_profile`, `agent_probe`, `agent_chat`, `zeroclaw_status`)
  - `pinas-cli`: `agent-profiles`, `agent-add`, `agent-probe`, and `chat` subcommands
  - `apps/pinas-app`: **Agent** tab in Device Detail (profile selector/editor built from presets, live Test Connection probe, ZeroClaw status, unified Chat UI, and jump to Terminal for CLI agents)
- **Phase 3: Network & Recipe Engine**
  - Added `recipes/wifi-client` and `validate_and_resolve_params` / `resolve_endpoints` in `pinas-recipes`
  - `pinas-core`: `recipe_engine` (snapshots, `0600` env files, 3-minute `systemd-run` auto-rollback watchdog, verify/commit/rollback, endpoint auto-registration) and `network` (`ip`/`nmcli`/`iw` parsers + pure-Rust `qrcodegen` inline SVG hotspot QR with PSK redaction)
  - `pinas-cli`: `recipe-check`, `recipe-apply`, `recipe-rollback`, `network`, and `wifi-scan`
  - `apps/pinas-app`: **Network** tab (USB/Wi-Fi/Hotspot cards, scannable QR, Wi-Fi scanner/connect) and live **Recipes** tab (`check` status badges, typed param forms, Apply/Rollback, parsed `JobEvent` logs)
  - Hardware fixes from live Pi Zero 2 W (Debian 13 trixie) USB testing: `/usr/sbin/iw` non-root PATH fallback and `sudo -n` fail-fast in `SshSession::exec_sudo`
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
