# PiNAS v1.0.0 — Draft Release Notes

> **DRAFT — NOT PUBLISHED.** Review this document and all local Phase 8 changes before tagging or pushing `v1.0.0`.

## Highlights

PiNAS is a single-codebase, pure-Rust control center for Raspberry Pi across **Windows, macOS, Linux, Android, and iOS** — designed for users who prefer a clean GUI over SSH command-line setup.

- **Agentless SSH-first architecture:** Zero mandatory daemon on the Pi, zero newly opened network ports, pure-Rust `russh` + `rustls` + `ring` (no OpenSSL or `libssh2`).
- **One-app setup & discovery (Phases 0–1):** Automatic USB gadget (`10.55.0.1`), mDNS IPv4, hotspot (`192.168.4.1`), and hostname discovery; TOFU host-key pinning; per-device Ed25519 SSH key swap; 4-step onboarding wizard; full `pinas` CLI parity.
- **Full device control (Phase 2):** Live CPU/temperature/RAM/network telemetry with sparklines and `vcgencmd` throttling alerts, `systemd` services, `apt` package manager & recommended apps, SFTP file browser/editor, `journalctl` log viewer, `config.txt` toggles/raw editor with backups, OS settings, and power controls with auto-reconnect.
- **Network & reversible recipes (Phase 3):** Pre-flight config snapshots, 3-minute `systemd-run` auto-rollback watchdog, `usb-gadget-ethernet`, `wifi-access-point`, `wifi-client`, Network Center with hotspot QR pairing.
- **Pluggable AI agents (Phase 4, ADR-0004):** Bring your own agent — **ZeroClaw** (ACP over SSH stdio, verified live on v0.9.1), **Generic ACP**, **Ollama** (SSH tunnel), **OpenAI-compatible HTTP/TLS**, or **Custom CLI** — with unified chat UI and API keys strictly in the OS vault.
- **NAS & storage (Phase 5):** System-disk protection (`mmcblk0` & OS mounts), guarded format wizard (serial + size + typed confirmation), persistent `nofail` UUID mounts, **Samba / Time Machine** shares (`wsdd2`), **NFS** exports, and **SMART** health checks.
- **OS flashing & cloud-init (Phase 6, desktop):** Official Raspberry Pi OS v4 catalog with offline fallback, removable-disk safety guard, pure-Rust `.xz` (`lzma-rs`) + SHA-256 (`ring`) writer, and cloud-init Wi-Fi + USB gadget pre-configuration.
- **First-class mobile (Phase 7):** **Android Keystore**-wrapped `EncryptedFileVault` (`AES-256-GCM`), **iOS Protected Data Keychain**, Android `MulticastLock` + edge-to-edge light/dark status-bar sync, encrypted short-lived QR device pairing (`pinas-pair://v1/...`, 6-digit PIN, 5-min TTL), hotspot onboarding helper, expanded touch terminal keyboard bar, and background-paused telemetry polling.
- **Streamlined, animated, international UI (Phase 8):** Minimal hardware-console design (monochrome stroke SVG icons, zero emojis, unified expandable **Catalog** combining `Agents | Recipes | Boards`, 3 desktop / 2 mobile nav tabs with zero dead options, context-aware Help drawer via `?` / button on every platform), 60fps transitions, skeleton shimmer loaders, animated metric bars, live status dot pulse, toggleable procedural Web Audio sound effects (`tap`, `toggle`, `success`, `error`, `notify`), keyboard focus rings, `prefers-reduced-motion`, ARIA roles, **10 international languages** (`English`, `Español`, `Français`, `Deutsch`, `Português`, `हिन्दी`, `中文`, `日本語`, `한국어`, `العربية` with RTL layout & automatic OS locale detection), hostile-input parser tests, and draft CI release workflow with `SHA256SUMS.txt`.

## Measured Footprint (Pre-Release Build)

| Metric | Value |
|---|---|
| `pinas` CLI release binary (`windows-x86_64`, thin-LTO, stripped) | `12.54 MiB` (`13,149,184` bytes) |
| Android cold start (`moto_g35_5G`, debug APK + Keystore unwrap) | `946 ms` |
| Pi Zero 2 W extra open listening ports | `0` |
| Pi Zero 2 W idle OS RAM used | `~140 / 415 MiB` (`0` swap) |
| `unsafe` blocks across `crates/` & `apps/` | `0` (`unsafe_code = "forbid"`) |

## Known Limitations / Pending Before Public 1.0

- **Hardware matrix sign-off:** Pi Zero 2 W (Debian 13 trixie, aarch64) is fully verified; Pi Zero W, 3 B+, 4 B, and 5 are pending real-hardware verification ([`docs/BOARD_SUPPORT.md`](BOARD_SUPPORT.md)).
- **Physical SD-card raw-flash E2E:** Pending when a spare SD card reader is attached.
- **iOS physical device test:** Core compiles on `aarch64-apple-ios` and `Info.ios.plist` is configured; physical device testing & TestFlight require macOS + Apple Developer signing.
- **Code signing & store listings:** Windows Authenticode, macOS notarization, Android Play upload keystore, and Tauri updater keys are optional hooks in `.github/workflows/release.yml` (see [`docs/RELEASING.md`](RELEASING.md)).
- **Password rotation reminder:** Rotate any temporary passwords used during initial hardware setup.

## Pre-Publish Checklist (for Maintainer Review)

- [ ] Review local `git diff` across Phase 8 files (`docs/`, `.github/workflows/`, `apps/pinas-app/`, `crates/pinas-core/`).
- [ ] Decide release version number (`0.1.0` vs `1.0.0`) and update `Cargo.toml` / `tauri.conf.json` if bumping from `0.0.1`.
- [ ] Commit & push to `main` and confirm all CI + App + iOS simulator jobs pass.
- [ ] Configure signing secrets (optional) and trigger **Release (Draft)** workflow.
- [ ] Verify downloaded installers against `SHA256SUMS.txt` before clicking **Publish release**.
