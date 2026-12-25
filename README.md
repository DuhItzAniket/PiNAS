<div align="center">

<a href="https://github.com/DuhItzAniket/PiNAS">
  <img src="docs/assets/banner.png" alt="PiNAS — Friendly Raspberry Pi Control Center" width="100%" />
</a>

<br />

<h3>A friendly, cross-platform control center for Raspberry Pi boards — no terminal required.</h3>

<p>
  Onboard your Pi in seconds, reach it over <strong>Wi-Fi, USB cable, or its own hotspot</strong>, manage services, files, and NAS shares, and plug in your choice of <strong>AI agent</strong> (ZeroClaw, Ollama, OpenClaw/ACP, or your own) — all from one native Rust app on <strong>Windows · macOS · Linux · Android · iOS</strong>.
</p>

<p>
  <a href="https://github.com/DuhItzAniket/PiNAS/actions/workflows/ci.yml"><img src="https://github.com/DuhItzAniket/PiNAS/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/DuhItzAniket/PiNAS/actions/workflows/app.yml"><img src="https://github.com/DuhItzAniket/PiNAS/actions/workflows/app.yml/badge.svg" alt="App Builds" /></a>
  <a href="https://github.com/DuhItzAniket/PiNAS/releases"><img src="https://img.shields.io/github/v/release/DuhItzAniket/PiNAS?include_prereleases&label=release&color=c51a4a" alt="Release" /></a>
  <img src="https://img.shields.io/badge/Rust-1.89%2B-dea584?logo=rust" alt="Rust 1.89+" />
  <img src="https://img.shields.io/badge/UI-Tauri%202%20%2B%20Leptos-24c8db?logo=tauri" alt="Tauri 2 + Leptos" />
  <img src="https://img.shields.io/badge/Platforms-Win%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-3b82f6" alt="Platforms" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-1f9d55" alt="License" /></a>
</p>

<p>
  <a href="#why-pinas">Why PiNAS</a> ·
  <a href="#features">Features</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="docs/guides/zeroclaw-terminal.md">ZeroClaw Guide</a> ·
  <a href="#documentation">Docs</a>
</p>

</div>

---

> [!NOTE]
> **Current milestones — Phases 2–4: Control, Network/Recipes & Pluggable AI Agents**
> PiNAS includes **onboarding, SSH/SFTP/PTY, failover, and terminal** *(Phase 1)*, **live telemetry, services, `apt` packages, SFTP browser, logs, `config.txt` backups, and OS settings** *(Phase 2)*, **Network Center (USB/Wi-Fi/Hotspot QR) and connection-safe recipe engine with 3-min auto-rollback** *(Phase 3)*, and **per-device pluggable AI agents with unified chat** *(Phase 4 — ZeroClaw, Generic ACP, Ollama, OpenAI-compatible, or Custom CLI)*.

> [!TIP]
> **Already running ZeroClaw on your Pi?** Follow the [ZeroClaw Terminal Guide](docs/guides/zeroclaw-terminal.md) to pick a provider, chat from your terminal, or tunnel the web dashboard over SSH.

---

## Why PiNAS?

Raspberry Pis make brilliant home servers, NAS boxes, and edge AI nodes — yet almost every guide assumes you live in a Linux shell. PiNAS bridges the gap between *"I flashed an SD card"* and *"my Pi just works"*.

| Common Raspberry Pi pain point | The PiNAS way |
|---|---|
| *"SSH works on Wi-Fi, why won't the USB cable work on Windows?"* | One-click **RNDIS + CDC-ECM composite USB gadget** with Microsoft OS descriptors — Windows loads its built-in driver automatically. |
| *"I want the Pi to broadcast its own hotspot **and** stay on my Wi-Fi."* | Creates a virtual `uap0` AP interface with a channel-follow watcher so both share the single radio cleanly. |
| *"I changed a network setting and locked myself out of the Pi."* | Every high-risk recipe snapshots configs and arms an on-Pi **watchdog auto-rollback** (`systemd-run`). |
| *"I don't want to type `ssh` or remember IP addresses and passwords."* | **Guided 4-step onboarding**: discovers your Pi, verifies its fingerprint, swaps your password for an OS-keychain SSH key, and fails over across USB / LAN / hotspot automatically. |
| *"How do I mount a USB drive and share it to Windows / macOS?"* | Safe **NAS / Storage wizards** *(Phase 5)* for formatting, UUID `fstab` mounts (`nofail`), Samba/NFS shares, and SMART health. |

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>🧭 Guided Onboarding & Keychain Security</h3>
      <ul>
        <li>Auto-discovers Pis via <strong>USB gadget</strong> (<code>10.55.0.1</code>), <strong>mDNS</strong> (<code>_ssh._tcp</code>), hostname, or <code>/24</code> scan.</li>
        <li>Displays the SHA256 host key fingerprint (<strong>TOFU</strong>) and hard-stops if it ever changes.</li>
        <li>Generates a per-device <strong>Ed25519 SSH key</strong>, stores secrets strictly in the OS keychain/keystore (never in SQLite), and redacts secrets from all logs and audit trails.</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>🔌 Multi-Path Connectivity & Failover</h3>
      <ul>
        <li>Reach any Pi over <strong>Home Wi-Fi / Ethernet</strong>, its <strong>own Wi-Fi Hotspot</strong>, or a <strong>USB data cable</strong>.</li>
        <li><code>SessionPool</code> tries endpoints by priority and fails over automatically if a link drops.</li>
        <li>Built-in <strong><code>xterm.js</code> VT100 terminal</strong> over SSH with quick keys (<code>Ctrl+C</code>, <code>Tab</code>, <code>Esc</code>) for when you want a shell.</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🧩 Versioned, Reversible Recipes</h3>
      <ul>
        <li>Board-aware automation bundles in <a href="recipes"><code>recipes/</code></a> with <code>check → apply → verify → rollback</code>.</li>
        <li>Ships with real-hardware-validated recipes for <strong>Pi Zero 2 W</strong>: <code>usb-gadget-ethernet</code>, <code>wifi-access-point</code>, and <code>zeroclaw-install</code>.</li>
        <li>Every action logs exact redacted commands in the <strong>Activity</strong> view so beginners can learn as they go.</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>🤖 Pluggable AI Agents & NAS Roadmap</h3>
      <ul>
        <li><strong>Bring your own agent</strong> — choose between <strong>ZeroClaw</strong>, any <strong>ACP</strong> CLI (OpenClaw, Claude Code, Gemini CLI, Codex), <strong>Ollama</strong>, <strong>OpenAI-compatible</strong> APIs, or a custom CLI (<a href="docs/adr/0004-pluggable-agent-backends.md">ADR-0004</a>).</li>
        <li><strong>Zero open ports</strong> for ACP chat (runs over SSH stdio) and localhost HTTP tunnels.</li>
        <li>Coming next: interactive recipe runner &amp; rollback <em>(Phase 3)</em>, unified Agent chat UI <em>(Phase 4)</em>, Samba/NFS NAS wizard <em>(Phase 5)</em>, SD card flashing <em>(Phase 6)</em>, and mobile polish <em>(Phase 7)</em>.</li>
      </ul>
    </td>
  </tr>
</table>

---

## Architecture

PiNAS uses **one pure-Rust core** across all five platforms. Everything runs over standard SSH (`russh`) with **no mandatory daemon** on the Pi and **no newly exposed network ports**.

```mermaid
flowchart LR
    subgraph Client["PiNAS App (Rust · Win / macOS / Linux / Android / iOS)"]
        UI["Leptos UI<br/>(WASM in Tauri 2 WebView + xterm.js)"]
        IPC["Typed Tauri IPC"]
        CORE["pinas-core<br/>SessionPool · Inventory · Redactor"]
        SSH["pinas-ssh<br/>(russh + SFTP + PTY)"]
        DISC["pinas-discovery<br/>(mDNS · USB · scan)"]
        STORE["pinas-store<br/>(SQLite + OS keychain)"]
        AG["pinas-agent<br/>(Pluggable ACP / HTTP / CLI)"]
        UI <--> IPC <--> CORE
        CORE --> SSH & DISC & STORE & AG
    end

    subgraph Pi["Raspberry Pi (Stock Pi OS)"]
        SSHD["sshd"]
        SYS["systemd · NetworkManager<br/>apt · Samba · disks"]
        ZC["Your AI agent<br/>(ZeroClaw · Ollama · ACP · CLI)"]
        SSHD --> SYS & ZC
    end

    SSH ==>|"SSH over USB cable / Wi-Fi LAN / Pi hotspot"| SSHD
```

**Core design commitments:**
1. **Agentless first** — works against a stock Raspberry Pi OS image over SSH (`pinasd` companion is optional).
2. **Zero open ports** — SFTP, terminal PTY, telemetry, and ACP agent chat all tunnel inside SSH.
3. **Pure-Rust transport** — `russh` + `ring` (no OpenSSL / `libssh2`), enforced in CI by `cargo-deny` so Android & iOS cross-compile cleanly.
4. **Reversible by default** — snapshots + watchdog rollback on network/boot edits.
5. **CLI parity** — `pinas-cli` drives the exact same `pinas-core` engine as the GUI.

👉 Deep dive: **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**

---

## Roadmap

| Phase | Milestone | Status | Highlights |
|---|---|:-:|---|
| **0** | **[Foundations](https://github.com/DuhItzAniket/PiNAS/issues/1)** | ✅ | Rust workspace, ADRs, `cargo-deny`, Tauri 2 + Leptos shell, Windows/Linux/Android APK builds |
| **1** | **[Connect](https://github.com/DuhItzAniket/PiNAS/issues/2)** | ✅ | SQLite + OS keychain vault, `russh` SSH/SFTP/PTY, Ed25519 onboarding, discovery, failover, 4-step GUI wizard, `xterm.js`, `pinas` CLI |
| **2** | **[Control](https://github.com/DuhItzAniket/PiNAS/issues/3)** | ✅ | Live telemetry & sparklines, throttling warnings, systemd services, `apt` packages, SFTP file browser, `journalctl` logs, `config.txt` editor with backups, system settings |
| **3** | **[Network](https://github.com/DuhItzAniket/PiNAS/issues/4)** | ✅ | Recipe engine (snapshots + 3-min watchdog rollback), `wifi-client` recipe, Network Center (USB/Wi-Fi/Hotspot QR), endpoint auto-registration |
| **4** | **[Pluggable Agents](https://github.com/DuhItzAniket/PiNAS/issues/5)** | ✅ | SQLite schema v2 profiles, ACP over SSH stdio (`zeroclaw-acp` v0.9.1 verified), pure-Rust OpenAI-compatible HTTP/TLS client (direct or SSH tunnel), unified Chat UI |
| **5** | **[NAS](https://github.com/DuhItzAniket/PiNAS/issues/6)** | ✅ | Disk discovery (`lsblk`), guarded format wizard, `nofail` UUID mounts, Samba/Time Machine & NFS recipes, SMART health, Storage UI |
| **6** | **[Flash](https://github.com/DuhItzAniket/PiNAS/issues/7)** | ✅ | Official OS catalog + offline fallback, removable-disk guard, pure-Rust `.xz` + SHA-256 writer, cloud-init pre-configuration, Flash SD UI |
| **7** | **[Mobile](https://github.com/DuhItzAniket/PiNAS/issues/8)** | ✅ | Android Keystore vault & MulticastLock, iOS Keychain & Bonjour, encrypted QR pairing, hotspot helper, touch terminal keys, background lifecycle |
| **8** | **[1.0](https://github.com/DuhItzAniket/PiNAS/issues/9)** | 🧪 | Hardening draft (local review): hostile-input tests, `SECURITY.md`, `RELEASING.md`, draft release workflow, a11y + 10-language i18n (w/ RTL), task guides, `mdBook` TOC |

👉 Full task checklists & risk register: **[docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md)**

---

## Quick Start

### 1. Headless CLI (`pinas`)

```bash
git clone https://github.com/DuhItzAniket/PiNAS.git
cd PiNAS

cargo test --workspace                                    # run unit & in-process SSH/failover tests
cargo run -p pinas-cli -- boards                          # list all 14 supported board families
cargo run -p pinas-cli -- discover --host RP              # find Pis over USB, mDNS, or hostname
cargo run -p pinas-cli -- add --name RP --host RP --user aniket --save-sudo
cargo run -p pinas-cli -- exec RP --sudo "vcgencmd measure_temp"
cargo run -p pinas-cli -- shell RP                        # interactive SSH shell
```

### 2. Cross-Platform GUI (`apps/pinas-app`)

Prerequisites: Rust stable (`1.89+`), `wasm32-unknown-unknown` target, `trunk`, and `tauri-cli` (see [apps/pinas-app/README.md](apps/pinas-app/README.md) for Windows/macOS/Linux/Android/iOS prerequisites).

```bash
cd apps/pinas-app
cargo tauri dev                                           # launch desktop GUI with live UI reload
cargo tauri build --debug --no-bundle                     # build desktop binary
cargo tauri android build --debug --apk --target aarch64  # build Android arm64 APK
```

> [!TIP]
> Prebuilt Windows, Linux, and Android APK artifacts are also uploaded on every CI run of [App Builds](https://github.com/DuhItzAniket/PiNAS/actions/workflows/app.yml).

---

<details>
<summary><strong>📁 Repository Layout</strong> — 9 library crates, CLI, Tauri + Leptos app, recipes &amp; docs</summary>

```text
PiNAS/
├── apps/
│   ├── pinas-app/          # Tauri 2 + Leptos (WASM) GUI for Win/macOS/Linux/Android/iOS
│   └── pinas-cli/          # Headless CLI driving pinas-core directly
├── crates/
│   ├── pinas-core/         # Device manager, SessionPool (failover), inventory, redactor
│   ├── pinas-protocol/     # I/O-free Serde types shared across backend & WASM UI
│   ├── pinas-ssh/          # Pure-Rust russh SSH/SFTP/PTY client & Ed25519 keygen
│   ├── pinas-discovery/    # USB gadget probe, mDNS (_ssh._tcp), hostname & /24 sweep
│   ├── pinas-store/        # SQLite v1 persistence + OS keychain/keystore vault
│   ├── pinas-boards/       # Embedded board capability database (14 Pi families)
│   ├── pinas-recipes/      # Recipe manifest parser, compatibility & output protocol
│   ├── pinas-agent/        # ZeroClaw ACP (JSON-RPC 2.0) framing & client
│   └── pinas-flash/        # SD-card image writer & cloud-init helper (Phase 6)
├── recipes/                # Built-in recipes (usb-gadget-ethernet, wifi-access-point, zeroclaw-install)
├── pi/pinasd/              # Optional on-Pi stdio companion daemon (Phase 2+)
└── docs/                   # Architecture, implementation plan, ADRs, board matrix, guides
```

</details>

<details>
<summary><strong>🧩 Supported Boards &amp; Platforms</strong> — Pi Zero 2 W hardware-verified, 14 board families mapped</summary>

- **Verified reference hardware:** **Raspberry Pi Zero 2 W** (Pi OS Lite 64-bit Trixie — USB RNDIS+ECM gadget, concurrent `wlan0` + `uap0` hotspot, ZeroClaw v0.9.1).
- **Mapped board families:** Pi Zero / Zero W · Zero 2 W · 2B · 3A+ · 3B / 3B+ · 4B · 400 · **Pi 5** · 500 · CM3 / CM3+ · CM4 · CM5.
- **Platforms:** Windows, macOS, Linux (full feature set + flashing in Phase 6); Android & iOS (SSH over LAN/AP, mDNS, terminal, agent chat, NAS management).

See the full capability table in **[docs/BOARD_SUPPORT.md](docs/BOARD_SUPPORT.md)** and platform table in **[docs/ARCHITECTURE.md#14-platform-matrix](docs/ARCHITECTURE.md#14-platform-matrix)**.

</details>

---

## Documentation

| Document | Description |
|---|---|
| **[Architecture](docs/ARCHITECTURE.md)** | System context, crate dependency rules, connectivity state machine, sequence diagrams, ER schema, and threat model |
| **[Implementation Plan](docs/IMPLEMENTATION_PLAN.md)** | Phased roadmap (Phases 0–8), task checklists, exit criteria, and risk register |
| **[Recipe Specification](docs/RECIPES.md)** | Manifest schema, script exit-code contract, progress directives, and rollback lifecycle |
| **[Board Support](docs/BOARD_SUPPORT.md)** | Hardware capability matrix across 14 Raspberry Pi board families |
| **[ZeroClaw Terminal Guide](docs/guides/zeroclaw-terminal.md)** | Step-by-step guide to running and testing ZeroClaw on your Pi right now |
| **[ADRs](docs/adr/)** | Decision records: Tauri 2 + Leptos · Agentless `russh` SSH · ZeroClaw via ACP |
| **[Security](SECURITY.md) · [Contributing](CONTRIBUTING.md)** | Vulnerability reporting and contribution workflow |

---

## License

Licensed under the **[Apache License, Version 2.0](LICENSE)**.
