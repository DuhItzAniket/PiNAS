<div align="center">

<img src="docs/assets/logo.png" alt="PiNAS logo" width="110" />

# PiNAS

**A friendly, cross-platform control center for Raspberry Pi boards: no terminal required.**

Add your Pi, and PiNAS handles SSH, networking, USB/Wi-Fi/hotspot access, storage and NAS shares, system services, and an on-device AI agent ([ZeroClaw](https://github.com/zeroclaw-labs/zeroclaw)), all from a clean GUI on **Windows · macOS · Linux · Android · iOS**.

![Status](https://img.shields.io/badge/status-Phase%200%20Foundations-blue)
![Language](https://img.shields.io/badge/built%20with-Rust-dea584?logo=rust)
![UI](https://img.shields.io/badge/UI-Tauri%202%20%2B%20Leptos-24c8db?logo=tauri)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-blue)
![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green)

</div>

---

## Why PiNAS?

Raspberry Pis are great home servers, NAS boxes, and AI edge devices, but almost every guide assumes you're comfortable with a Linux shell. Common pain points:

- *"SSH works but I can't reach the Pi over the USB cable."* (RNDIS driver issues on Windows)
- *"I want the Pi to have its own hotspot **and** stay on my Wi-Fi."*
- *"How do I mount a USB drive and share it on my network?"*
- *"I changed a network setting and now I can't reach the Pi at all."*

PiNAS turns these into **guided, reversible, one-click workflows**, and it always shows the exact commands it runs, so beginners can learn as they go.

## ✨ Planned features

| Area | What you get |
|---|---|
| **Device onboarding** | Pick a board type → already flashed? → find it (mDNS / IP / USB) → login → verify the Pi's identity (host-key check) → done. PiNAS swaps the password for a per-device SSH key. |
| **Flash & pre-configure** *(desktop)* | Download a Pi OS image, write it to an SD card, and pre-seed hostname, user, Wi-Fi, SSH, USB networking, and hotspot via cloud-init. |
| **Multi-path connectivity** | Reach your Pi over **LAN Wi-Fi**, its **own Access Point**, or a **USB cable** (RNDIS + CDC-ECM gadget). The app switches between them automatically. |
| **Dashboard** | CPU, temperature, throttling, RAM, disks, network, and uptime at a glance. |
| **Network center** | Wi-Fi networks, hotspot, USB gadget, static IP. Every change uses **automatic rollback**: if the app loses contact, the Pi reverts on its own. |
| **NAS / Storage** | Detect disks, format/mount safely, create Samba (SMB) / NFS shares, check SMART health, set up a Time Machine target. |
| **System** | Services (systemd), packages (apt), updates, `config.txt` editor with backups, users, logs, reboot/shutdown. |
| **Files** | SFTP file browser with drag-and-drop upload/download. |
| **Terminal** | Full built-in terminal for when you *do* want the CLI. |
| **AI Agent** | Install and configure **ZeroClaw**, pick a provider/model, chat with the on-device agent, manage cron jobs and skills. |
| **Recipes** | Versioned, idempotent automation bundles (e.g. "USB Ethernet", "Hotspot + Wi-Fi", "Samba NAS") with built-in board compatibility checks. |

## 🏗️ Architecture at a glance

```mermaid
flowchart LR
    subgraph Client["PiNAS App (Rust)"]
        UI["Leptos UI<br/>(WASM in Tauri WebView)"]
        IPC["Tauri commands & events"]
        CORE["pinas-core<br/>devices · sessions · jobs · recipes"]
        SSH["pinas-ssh<br/>(russh + SFTP)"]
        DISC["pinas-discovery<br/>(mDNS · USB · scan)"]
        STORE["pinas-store<br/>(SQLite + OS keychain)"]
        AG["pinas-agent<br/>(ZeroClaw ACP client)"]
        UI <--> IPC <--> CORE
        CORE --> SSH & DISC & STORE & AG
    end

    subgraph Pi["Raspberry Pi"]
        SSHD["sshd"]
        SYS["systemd · NetworkManager<br/>apt · Samba · disks"]
        ZC["ZeroClaw agent"]
        PD["pinasd (optional)<br/>JSON-RPC over SSH stdio"]
        SSHD --> SYS & ZC & PD
    end

    SSH ==>|"SSH over Wi-Fi LAN / Pi hotspot / USB cable"| SSHD
```

**Key design principles**

1. **Agentless first.** Everything works over plain SSH on a stock Pi OS. An optional companion daemon (`pinasd`) adds richer telemetry later.
2. **Zero open ports.** The agent chat, telemetry, and SFTP all run *inside* the SSH connection. Nothing new is exposed on your network.
3. **Reversible by default.** Risky changes (network, `config.txt`, disks) are staged, backed up, and rolled back automatically if they fail.
4. **Transparent.** Every action shows the commands it will run. Nothing is hidden.
5. **One Rust core, five platforms.** Shared crates; only thin platform adapters differ.

👉 Full details: **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**

## 🗺️ Roadmap

| Phase | Milestone | Highlights |
|---|---|---|
| 0 | **Foundations** ✅ | Workspace, CI, ADRs, Tauri + Leptos shell building on desktop & mobile |
| 1 | **Connect** (desktop MVP) | Device registry, add-device wizard, SSH keys, host-key trust, discovery, terminal |
| 2 | **Control** | Dashboard, services, packages, files (SFTP), logs, power, `config.txt` |
| 3 | **Network** | Recipe engine, Wi-Fi, hotspot, USB gadget, static IP, auto-rollback |
| 4 | **Agent** | ZeroClaw install / configure / service / chat (ACP), cron & skills |
| 5 | **NAS** | Disks, mounts, Samba/NFS, SMART, Time Machine |
| 6 | **Flash** | Image writer + cloud-init pre-configuration |
| 7 | **Mobile** | Android & iOS polish (keystore, mDNS, QR pairing) |
| 8 | **1.0** | Security review, auto-update, i18n, accessibility, docs |

👉 Full plan with tasks and exit criteria: **[docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md)**

## 🧩 Supported boards (target)

Any Raspberry Pi that runs Raspberry Pi OS (or a Debian-based distro) with SSH. Capabilities are detected per board. See **[docs/BOARD_SUPPORT.md](docs/BOARD_SUPPORT.md)**.

Pi Zero / Zero W · **Zero 2 W** · 3A+ / 3B / 3B+ · 4B · 400 · **5** · 500 · CM3 / CM4 / CM5 · *other Debian-based SBCs (generic mode)*

## 📁 Repository layout

```
PiNAS/
├── apps/
│   ├── pinas-app/        # Tauri 2 + Leptos GUI (desktop + mobile)   [Phase 0]
│   └── pinas-cli/        # Headless CLI over the same core (dev/test, power users)
├── crates/
│   ├── pinas-core/       # Domain model, device manager, job runner
│   ├── pinas-protocol/   # Serde types shared by UI (WASM) and backend
│   ├── pinas-ssh/        # SSH/SFTP transport, sudo exec, port forwarding
│   ├── pinas-discovery/  # mDNS, USB-gadget detection, subnet probe
│   ├── pinas-store/      # SQLite + OS keychain secret vault
│   ├── pinas-recipes/    # Recipe format, planner, executor, rollback
│   ├── pinas-boards/     # Board capability database
│   ├── pinas-agent/      # ZeroClaw ACP (JSON-RPC 2.0) client
│   └── pinas-flash/      # SD-card image writer (desktop only)
├── pi/pinasd/            # Optional on-Pi companion daemon             [Phase 2+]
├── recipes/              # Built-in recipes (TOML + shell)
└── docs/                 # Architecture, plan, ADRs, specs
```

## 🚀 Getting started (developers)

> PiNAS has completed **Phase 0 (Foundations)**: the Rust workspace, CLI, and Tauri 2 + Leptos GUI shell build and run with typed IPC (showing demo devices alongside the real board and recipe catalogs). Live SSH onboarding arrives in **Phase 1**.

```bash
git clone https://github.com/DuhItzAniket/PiNAS.git
cd PiNAS

# Core workspace & CLI
cargo build --workspace
cargo test --workspace
cargo run -p pinas-cli -- boards        # list known boards & capabilities

# GUI app (Windows / macOS / Linux / Android / iOS)
cd apps/pinas-app
cargo tauri dev                         # desktop app with live UI reload
```

Prerequisites: Rust stable (see `rust-toolchain.toml`), plus `trunk` and `tauri-cli` for the GUI. Full desktop/mobile setup instructions are in **[apps/pinas-app/README.md](apps/pinas-app/README.md)**.

## 📚 Documentation

- [Architecture](docs/ARCHITECTURE.md): components, data flow, diagrams
- [Implementation Plan](docs/IMPLEMENTATION_PLAN.md): phases, tasks, exit criteria
- [Recipe Specification](docs/RECIPES.md): how automation bundles work
- [Board Support](docs/BOARD_SUPPORT.md): capability matrix
- [ZeroClaw Terminal Guide](docs/guides/zeroclaw-terminal.md): test ZeroClaw on your Pi right now
- [Architecture Decision Records](docs/adr/): why we chose what we chose
- [Security Policy](SECURITY.md) · [Contributing](CONTRIBUTING.md)

## 🤝 Contributing

Contributions, ideas, and board testing reports are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## 📜 License

Dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

---

<sub>**Topics:** `raspberry-pi` `rust` `tauri` `leptos` `nas` `home-server` `self-hosted` `ssh` `gui` `cross-platform` `android` `ios` `iot` `zeroclaw` `ai-agent` `raspberry-pi-zero-2w` `samba` `network-manager`</sub>
