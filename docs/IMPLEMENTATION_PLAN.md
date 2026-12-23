# PiNAS Implementation Plan

> Status: **Draft v0.1**. Companion to [ARCHITECTURE.md](ARCHITECTURE.md). Each phase maps to a GitHub milestone. Effort estimates assume **one developer working part-time** and are deliberately rough; they exist only to order and size the work.

## Contents
- [Guiding principles](#guiding-principles)
- [Phase overview](#phase-overview)
- [Phase 0: Foundations](#phase-0-foundations)
- [Phase 1: Connect (desktop MVP)](#phase-1-connect-desktop-mvp)
- [Phase 2: Control](#phase-2-control)
- [Phase 3: Network & recipe engine](#phase-3-network--recipe-engine)
- [Phase 4: ZeroClaw agent](#phase-4-zeroclaw-agent)
- [Phase 5: NAS & storage](#phase-5-nas--storage)
- [Phase 6: Flash & provisioning](#phase-6-flash--provisioning)
- [Phase 7: Mobile](#phase-7-mobile)
- [Phase 8: 1.0 hardening](#phase-8-10-hardening)
- [Post-1.0 ideas](#post-10-ideas)
- [Risk register](#risk-register)
- [Definition of done](#definition-of-done)
- [UI map](#ui-map)

---

## Guiding principles

1. **Vertical slices.** Every phase ships something a user can try end to end, starting with desktop.
2. **CLI parity.** Every feature is reachable through `pinas-cli` first. The GUI is a view over the same core, so integration tests drive the CLI.
3. **Mobile compiles from day one.** Android/iOS targets build in CI starting in Phase 0, even though mobile UX polish comes in Phase 7. That prevents dependency surprises (e.g. a crate that needs OpenSSL).
4. **Recipes over ad-hoc code.** Anything that changes Pi configuration becomes a recipe with check/apply/verify/rollback.
5. **Real hardware validation.** Every phase is validated on at least a **Pi Zero 2 W** (the reference board, low RAM) and a **Pi 5**.

## Phase overview

```mermaid
flowchart LR
    P0["P0 Foundations"] --> P1["P1 Connect<br/>(desktop MVP)"]
    P1 --> P2["P2 Control"]
    P1 --> P3["P3 Network +<br/>Recipe engine"]
    P2 --> P4["P4 Agent"]
    P3 --> P4
    P3 --> P5["P5 NAS"]
    P2 --> P5
    P3 --> P6["P6 Flash"]
    P2 --> P7["P7 Mobile"]
    P4 --> P7
    P5 --> P8["P8 1.0"]
    P6 --> P8
    P7 --> P8
```

| Phase | Theme | Est. effort | Release |
|---|---|---|---|
| 0 | Foundations | 2 weeks | `v0.0.x` |
| 1 | Connect | 3–4 weeks | `v0.1.0` (desktop preview) |
| 2 | Control | 3 weeks | `v0.2.0` |
| 3 | Network & recipes | 3–4 weeks | `v0.3.0` |
| 4 | Agent | 2–3 weeks | `v0.4.0` |
| 5 | NAS | 3 weeks | `v0.5.0` |
| 6 | Flash | 3 weeks | `v0.6.0` |
| 7 | Mobile | 3–4 weeks | `v0.7.0` (Android beta, iOS TestFlight) |
| 8 | 1.0 hardening | 3 weeks | `v1.0.0` |

---

## Phase 0: Foundations

**Goal:** a repo where every crate, the Tauri shell, and all five targets build in CI.

| # | Task | Crate / area |
|---|---|---|
| 0.1 | Cargo workspace, `rust-toolchain.toml`, shared lints (`[workspace.lints]`), `rustfmt.toml` | root |
| 0.2 | Crate skeletons per [architecture](ARCHITECTURE.md#5-crate-map--dependency-rules) | `crates/*` |
| 0.3 | `pinas-protocol`: core types (`DeviceId`, `Board`, `Endpoint`, `JobEvent`, errors), compiled for `wasm32-unknown-unknown` | protocol |
| 0.4 | `pinas-boards`: board capability DB (TOML embedded with `include_str!`) + model-string matcher | boards |
| 0.5 | Tauri 2 + Leptos (CSR/Trunk) "hello device list" app with design tokens & dark/light theme | `apps/pinas-app` |
| 0.6 | Tauri mobile init: `tauri android init`, `tauri ios init`; app builds on emulator/simulator | app |
| 0.7 | CI: fmt, clippy `-D warnings`, test (Win/macOS/Linux), `wasm32` check, Android build, iOS build (macOS runner), `cargo-deny` | `.github/workflows` |
| 0.8 | ADRs 0001–0003 accepted; CONTRIBUTING, SECURITY, issue/PR templates | docs |

**Exit criteria**
- [ ] `cargo build --workspace` and `cargo test --workspace` pass on all three desktop OSes in CI
- [ ] Tauri app launches on Windows, macOS, Linux, the Android emulator, and the iOS simulator
- [ ] `pinas-protocol` compiles to WASM, and the UI renders a mock device list from typed IPC

---

## Phase 1: Connect (desktop MVP)

**Goal:** a non-technical user can add a Pi, connect securely, and open a terminal, all without typing an SSH command.

| # | Task | Notes |
|---|---|---|
| 1.1 | `pinas-store`: SQLite schema v1 (devices, endpoints, credentials, host_keys, audit), migrations | `rusqlite` bundled |
| 1.2 | Secret vault abstraction + desktop `keyring` backend | Trait `SecretVault` so mobile backends plug in later |
| 1.3 | `pinas-ssh`: connect (password/key), host-key callback, `exec`, streaming stdout/stderr, keep-alive | `russh` |
| 1.4 | `exec_sudo` (stdin password, no PTY), temp-script upload via SFTP, cleanup | Pattern validated on the Zero 2 W |
| 1.5 | Key bootstrap: generate ed25519 per device, install to `authorized_keys`, verify key login | `ssh-key` |
| 1.6 | Host-key TOFU: fingerprint UI, persisted trust, mismatch hard stop | |
| 1.7 | `pinas-discovery`: mDNS (`_ssh._tcp`, `_workstation._tcp`), USB gadget probe (`10.55.0.1`, `10.55.1.1`), hostname resolution, optional /24 TCP:22 sweep | Results stream in as they're found |
| 1.8 | Inventory script → `DeviceInventory` (model, revision, OS, kernel, arch, RAM, disks, interfaces, hostname) | Single POSIX `sh` script, JSON out |
| 1.9 | `SessionPool` with multi-endpoint failover + connection state machine | See architecture §6 |
| 1.10 | Add-Device wizard UI (board picker with photos → flashed? → discover → credentials → trust → bootstrap → inventory) | "Not flashed" links to the Phase 6 placeholder |
| 1.11 | Device list + device detail shell (status pill, active endpoint, last seen) | |
| 1.12 | Terminal page: xterm.js ↔ SSH PTY channel, resize, copy/paste | |
| 1.13 | `pinas-cli`: `add`, `list`, `connect`, `exec`, `shell` | Integration-test harness |
| 1.14 | Integration tests: Debian container with sshd (password + key, sudo) | `testcontainers` |

**Exit criteria**
- [ ] A fresh Pi OS Lite device can be added through the wizard in under 2 minutes
- [ ] After onboarding, the password isn't needed for login (key auth). The sudo password is stored only if the user opts in.
- [ ] Unplugging Wi-Fi with USB connected → the session fails over to USB automatically
- [ ] No secret appears in logs (verified by a test that greps the log output)

---

## Phase 2: Control

**Goal:** the everyday admin tasks people currently look up on forums.

| # | Task | Notes |
|---|---|---|
| 2.1 | Telemetry (agentless): JSON metrics script, collector with adaptive polling | CPU, temp, throttling flags decoded, RAM, swap, disks, net, uptime |
| 2.2 | Dashboard UI: cards + sparklines; throttling/under-voltage warnings in plain language | e.g. "Your power supply is too weak" |
| 2.3 | Services: list/start/stop/restart/enable/disable systemd units, view journal | Hide noise; "favorites" |
| 2.4 | Packages: apt update/upgrade with progress, search/install/remove, "recommended apps" catalog | Lock handling (`dpkg` lock waits) |
| 2.5 | Power: reboot / shutdown with "wait for it to come back" UX | Uses reconnect logic |
| 2.6 | Files: SFTP browser (list, upload, download, rename, delete, mkdir, permissions), drag & drop | Desktop first |
| 2.7 | Logs viewer: `journalctl` with filters (unit, priority, since) | Streaming |
| 2.8 | `config.txt` / `cmdline.txt` editor: structured toggles (camera, I2C, SPI, UART, overlays) + raw mode; backup and validate before write | Reboot prompt |
| 2.9 | Hostname, timezone, locale, Wi-Fi country, users & passwords | Wraps `raspi-config nonint` where available |
| 2.10 | Activity log UI (from `AuditLog`) with a "show commands" view | Educational aspect |
| 2.11 | `pinasd` v0 (optional): `pinasd --stdio` metrics stream, cross-compiled for aarch64/armv7/armv6 | Install/uninstall from the UI |

**Exit criteria**
- [ ] Dashboard updates live on a Zero 2 W with < 2% average CPU overhead from polling
- [ ] Can update the OS, install a package, and restart a service without a terminal
- [ ] `config.txt` edits are always backed up and can be restored from the UI

---

## Phase 3: Network & recipe engine

**Goal:** the multi-path connectivity setup (USB + Wi-Fi + hotspot) becomes one-click and impossible to brick.

| # | Task | Notes |
|---|---|---|
| 3.1 | `pinas-recipes`: manifest parser (TOML), param schema → auto-generated forms | See [RECIPES.md](RECIPES.md) |
| 3.2 | Planner: compatibility (board capabilities, OS, arch), `check`, preview diff (files, packages, services, reboot needed) | |
| 3.3 | Executor: snapshot → apply → verify → commit/rollback; state markers in `/var/lib/pinas/recipes` | |
| 3.4 | **Connection-safe apply**: on-Pi watchdog (`systemd-run` timer) + reconnect + confirm | Architecture §7.3 |
| 3.5 | Recipe `usb-gadget-ethernet`: configfs RNDIS (MS OS descriptors) + ECM composite, NM shared profiles, no-gateway DHCP | Ported from the working Zero 2 W setup |
| 3.6 | Recipe `wifi-access-point`: `uap0` virtual iface, NM AP profile, channel-follow dispatcher, SSID/password/band params | Concurrent STA+AP |
| 3.7 | Recipe `wifi-client`: scan, add/remove/prioritize networks, hidden SSIDs, enterprise later | `nmcli` |
| 3.8 | Recipe `static-ip` and DHCP reservation helper | |
| 3.9 | Network Center UI: interface cards (Wi-Fi, hotspot, USB, Ethernet), connected clients on the hotspot, QR code to join the hotspot | |
| 3.10 | Endpoint auto-registration: applying the USB/AP recipes adds the matching endpoints to the device | |
| 3.11 | Recipe test harness: idempotency cycle in a systemd container + QEMU arm64 | CI |

**Exit criteria**
- [ ] On a fresh Zero 2 W, one click enables USB Ethernet. Windows connects with **no manual driver install**.
- [ ] One click enables the hotspot while the Pi stays on home Wi-Fi. A phone can join via QR code and reach the Pi.
- [ ] Deliberately applying a broken Wi-Fi config auto-reverts within 2 minutes with no user action
- [ ] Every recipe passes `check → apply → verify → rollback → check` in CI

---

## Phase 4: Pluggable AI Agents

**Goal:** let users pick, configure, and chat with whichever AI agent fits their Pi (ZeroClaw, Ollama, OpenClaw / generic ACP, OpenAI-compatible servers, or a custom CLI).

| # | Task | Notes |
|---|---|---|
| 4.1 | Agent preset registry & profile selector (`pinas-agent`, `AgentTransportKind`, `AgentPreset`, `AgentProfile`) | ZeroClaw, Generic ACP, Ollama, OpenAI-compatible, Custom CLI ([ADR-0004](adr/0004-pluggable-agent-backends.md)) |
| 4.2 | ZeroClaw preset: `zeroclaw-install` recipe, provider setup (`quickstart` via stdin), schema-driven settings, service panel, `doctor`/`cron`/`skills`, optional gateway tunnel | Optional first-class preset |
| 4.3 | Generic ACP client (`pinas-agent`): JSON-RPC 2.0 (`initialize`, `session/new`, `session/prompt`, `session/stop`) over `AsyncRead + AsyncWrite` | Works with ZeroClaw, OpenClaw, Claude Code, Gemini CLI, Codex, etc. |
| 4.4 | OpenAI-compatible HTTP client (`ollama`, `llama.cpp`, `vLLM`, `LM Studio`, `OpenRouter`) with optional SSH local port-forward | Zero open ports for local models |
| 4.5 | Custom CLI preset: launch any user-defined agent command inside the SSH PTY terminal | Full escape hatch |
| 4.6 | Unified Chat UI: streaming messages, markdown/code blocks, stop button, session list, per-device agent switcher | |

**Exit criteria**
- [ ] Users can choose between ZeroClaw, Generic ACP, Ollama, OpenAI-compatible, or a Custom CLI per device
- [ ] ACP chat opens zero network ports on the Pi (verified with `ss -tlnp`)
- [ ] API keys never appear in process lists, logs, or the PiNAS SQLite database

---

## Phase 5: NAS & storage

**Goal:** live up to the name. Turn a Pi plus a USB drive into a home NAS, safely.

| # | Task | Notes |
|---|---|---|
| 5.1 | Disk discovery: `lsblk -J -b -o …`, `blkid`, removable/USB/NVMe detection, SMART capability | |
| 5.2 | Format wizard (ext4 / exFAT / btrfs-later) with typed confirmation and identity check (serial + size) | Never offered for the boot disk |
| 5.3 | Persistent mounts: fstab by UUID with `nofail,x-systemd.device-timeout`, mount/unmount, ownership | Prevents boot hangs when a drive is missing |
| 5.4 | Recipe `samba-share`: install Samba, create share, Samba users, guest toggle, Windows discovery (`wsdd2`) | |
| 5.5 | Time Machine target (Samba `vfs_fruit`) | macOS users |
| 5.6 | NFS export (advanced) | |
| 5.7 | SMART health (`smartctl`), temperature, spin-down (`hdparm`) | Warn on USB bridges without SMART passthrough |
| 5.8 | Storage UI: disks, partitions, usage bars, shares, connected clients, "open share" deep link per OS | |
| 5.9 | Media/extras catalog (optional recipes): MiniDLNA, Syncthing, Docker | |
| 5.10 | Backups: rsync/restic scheduled jobs to another disk or share | Stretch |

**Exit criteria**
- [ ] Plug a USB drive → format → share → open it from Windows Explorer / macOS Finder, all from PiNAS
- [ ] Rebooting with the drive unplugged doesn't hang boot
- [ ] Destructive actions require typed confirmation and refuse the system disk

---

## Phase 6: Flash & provisioning

**Goal:** "Not flashed yet?" becomes a guided path inside PiNAS (desktop).

| # | Task | Notes |
|---|---|---|
| 6.1 | OS catalog: fetch Raspberry Pi's official OS list JSON, filter by board/arch, cache | Pi OS Lite / Desktop, 32/64-bit |
| 6.2 | Download manager: resume, SHA256 verify, `.xz` streaming decompression | |
| 6.3 | Removable-disk enumeration per OS (Windows `SetupAPI`/WMI, macOS `diskutil`, Linux `udisks2`/sysfs) | Removable-only, size sanity |
| 6.4 | Elevated raw writer helper (Windows: UAC-elevated helper; macOS: `authopen`; Linux: `pkexec`/udisks2) with progress + read-back verify | Separate minimal binary |
| 6.5 | Pre-configuration: cloud-init `user-data` (user, password hash, SSH key, hostname, locale, timezone), `network-config` (Wi-Fi), `meta-data`; legacy `firstrun.sh` fallback | No ext4 writes needed |
| 6.6 | Optional first-boot recipes baked in: USB gadget, hotspot (so a brand-new Pi is reachable over USB on first boot) | |
| 6.7 | Hand-off: after eject, the wizard waits for the Pi to appear (mDNS/USB) and continues onboarding with the pre-installed key, so no password typing is needed | |

**Exit criteria**
- [ ] Blank SD card → flashed, pre-configured, booted, and onboarded without the user touching a terminal or Raspberry Pi Imager
- [ ] Writing to a non-removable disk is impossible through the UI

---

## Phase 7: Mobile

**Goal:** a first-class Android and iOS experience.

| # | Task | Notes |
|---|---|---|
| 7.1 | Responsive layout pass: bottom nav, touch targets, mobile terminal keyboard bar (Ctrl, Tab, arrows, Esc) | |
| 7.2 | Android Keystore secret vault (Tauri plugin, Kotlin) | |
| 7.3 | iOS Keychain vault (`keyring` apple-native) + local-network permission prompt + Bonjour service declarations | `NSLocalNetworkUsageDescription`, `NSBonjourServices` |
| 7.4 | Android `MulticastLock` plugin for mDNS | |
| 7.5 | QR pairing: desktop shows a QR (encrypted, short-lived device profile + key) → mobile imports | Avoids retyping credentials |
| 7.6 | Join-hotspot helper: scan QR / use platform Wi-Fi suggestion APIs to join the Pi's AP | |
| 7.7 | Lifecycle: pause telemetry in the background, reconnect on resume | |
| 7.8 | Android USB OTG + ECM experiment (desktop-only feature flag until proven) | Experimental |
| 7.9 | Store readiness: icons, screenshots, privacy labels, signing, Play internal testing, TestFlight | |

**Exit criteria**
- [ ] All Phase 1–5 features except flashing work on Android and iOS
- [ ] A phone can onboard a Pi via its hotspot with no other network present

---

## Phase 8: 1.0 hardening

| # | Task |
|---|---|
| 8.1 | Security review: threat model walkthrough, `cargo-audit`/`cargo-deny` clean, fuzz parsers (`cargo-fuzz`) |
| 8.2 | Signed auto-update (desktop), signed recipes, reproducible release pipeline |
| 8.3 | Code signing: Windows Authenticode, macOS notarization, Android keystore, iOS distribution |
| 8.4 | Accessibility (keyboard nav, screen-reader labels, contrast), i18n framework (Fluent) with EN + HI as first locales |
| 8.5 | User docs site (mdBook) with task-based guides ("Make a NAS", "Use USB cable", "Chat with your Pi") |
| 8.6 | Hardware test matrix sign-off: Zero W, Zero 2 W, 3B+, 4B, 5 |
| 8.7 | Performance: app cold start < 2 s desktop; memory budget; Zero 2 W overhead budget |

**Exit criteria:** all phase exit criteria still green; zero known high-severity security issues; installers for all five platforms published.

---

## Post-1.0 ideas
- Remote access via Tailscale/WireGuard recipe (`Remote` endpoint kind)
- Fleet view: run a recipe on many Pis at once, group by tags
- Docker/Compose app catalog (Home Assistant, Pi-hole, Jellyfin, Nextcloud)
- GPIO / I2C / camera playground with live previews
- Generic SBC support (Orange Pi, Radxa, Banana Pi) via capability probing
- Plugin system for community recipes (signed registry)
- Agent "copilot" mode: ZeroClaw proposes PiNAS recipes, and the user approves them in the GUI

---

## Risk register

| # | Risk | Impact | Likelihood | Mitigation |
|---|---|---|---|---|
| R1 | Tauri mobile / Leptos ecosystem gaps (plugins, WebView quirks) | High | Medium | Build mobile in CI from P0; keep platform code in small plugins; Dioxus as fallback ([ADR-0001](adr/0001-ui-stack.md)) |
| R2 | `russh` missing a feature or interop bug with OpenSSH | Medium | Low | Integration tests against real OpenSSH; transport trait allows swapping implementations |
| R3 | Network recipes lock users out | High | Medium | Watchdog rollback, multi-endpoint reconnect, USB as an out-of-band path |
| R4 | Pi OS changes (Bookworm → Trixie → next): NetworkManager/netplan/cloud-init differences | Medium | High | OS-version gates in recipes; HIL tests per OS release |
| R5 | Raw disk writing needs elevation and is platform-fragile | Medium | Medium | Separate minimal helper; extensive dry-run tests; Phase 6 is isolated |
| R6 | ZeroClaw CLI/ACP changes between versions | Medium | Medium | Pin tested versions; capability probe via `initialize`; contract tests |
| R7 | iOS restrictions (local network, background, no USB) | Medium | High | Documented limitations; LAN/AP-only on iOS |
| R8 | Low RAM on Zero-class boards (512 MB) | Medium | Medium | Agentless by default; `pinasd` budget < 5 MB RSS; avoid heavy apt operations in parallel |
| R9 | Scope creep (NAS + agent + flasher + mobile) | High | High | Strict phase gates; post-1.0 list; vertical slices |

---

## Definition of done

A task is done when:
1. The code is merged with tests (unit, plus integration where relevant), and CI is green on all targets.
2. Any feature that changes the Pi is implemented as a recipe or job with an audit entry and a "show commands" view.
3. Errors are mapped to plain-language messages with a suggested fix.
4. No secrets appear in logs (redaction test passes).
5. User docs are updated for user-facing changes, and the CHANGELOG has an entry.
6. It's validated on the Pi Zero 2 W reference board (and on Pi 5 for storage/network changes).

---

## UI map

```mermaid
flowchart TB
    HOME["🏠 Devices"] --> ADD["➕ Add device wizard"]
    HOME --> DEV["📟 Device"]
    DEV --> DASH["📊 Dashboard"]
    DEV --> NET["📶 Network<br/>Wi-Fi · Hotspot · USB · IP"]
    DEV --> STO["💾 Storage / NAS<br/>Disks · Shares · Health"]
    DEV --> SYSP["⚙️ System<br/>Services · Packages · Boot config · Users · Power"]
    DEV --> FILES["📁 Files"]
    DEV --> TERM["⌨️ Terminal"]
    DEV --> AGENT["🤖 Agent<br/>Chat · Settings · Service · Cron · Skills"]
    DEV --> RECP["🧩 Recipes & Activity"]
    HOME --> SET["🔧 App settings<br/>Theme · Updates · Keys · Diagnostics"]
    ADD --> FLASH["💿 Flash SD card (desktop)"]
```
