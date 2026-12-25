# Board Support

PiNAS detects the board from `/proc/device-tree/model` and resolves its capabilities from the embedded database [`crates/pinas-boards/data/boards.toml`](../crates/pinas-boards/data/boards.toml). Recipes declare required capabilities, so the UI only offers what the board can do.

**Legend:** ✅ supported · ❌ not available · ⚠️ depends on carrier board / variant · 🧪 verified on real hardware by the PiNAS team

| Board | Arch (64-bit OS) | USB gadget (cable networking) | Wi-Fi | Wi-Fi + Hotspot at once | Ethernet | NVMe | ZeroClaw prebuilt | Verified |
|---|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| Pi Zero | armv6 (32-bit only) | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ (source / unsupported) | |
| Pi Zero W | armv6 (32-bit only) | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ (source / unsupported) | |
| **Pi Zero 2 W** | aarch64 | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | 🧪 |
| Pi 2 Model B | armv7 | ❌ | ❌ | ❌ | ✅ | ❌ | ✅ (armv7) | |
| Pi 3 Model B / B+ | aarch64 | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | |
| Pi 3 Model A+ | aarch64 | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | |
| Pi 4 Model B | aarch64 | ✅ (USB-C port) | ✅ | ✅ | ✅ | ❌ | ✅ | |
| Pi 400 | aarch64 | ⚠️ untested | ✅ | ✅ | ✅ | ❌ | ✅ | |
| **Pi 5** | aarch64 | ✅ (USB-C port) | ✅ | ✅ | ✅ | ✅ (HAT) | ✅ | |
| Pi 500 | aarch64 | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | |
| Compute Module 3 / 3+ | aarch64 | ⚠️ | ❌ | ❌ | ⚠️ | ❌ | ✅ | |
| Compute Module 4 | aarch64 | ⚠️ (`otg_mode`) | ⚠️ | ⚠️ | ⚠️ | ⚠️ | ✅ | |
| Compute Module 5 | aarch64 | ✅ | ⚠️ | ⚠️ | ⚠️ | ⚠️ | ✅ | |
| Other Debian SBC | varies | probe | probe | probe | probe | probe | by arch | |

Sources: USB gadget support follows Raspberry Pi's own `rpi-usb-gadget` supported-device list. Concurrent Wi-Fi client + hotspot relies on the Broadcom/Cypress driver's `#{ managed } <= 1, #{ AP } <= 1, #channels <= 1` interface combination (confirmed with `iw list` on the Zero 2 W). Both interfaces must share one channel, so PiNAS keeps the hotspot on the upstream Wi-Fi's channel automatically.

## Notes per board

- **Pi Zero 2 W (reference board):** 512 MB RAM. Validated configuration: Pi OS Lite 64-bit (Trixie), USB composite gadget (RNDIS + ECM, Windows auto-driver), concurrent STA + AP via `uap0`, ZeroClaw v0.9.1 prebuilt.
- **Pi 4 / Pi 5 USB gadget:** uses the USB-C *power* port. The host must supply enough power, or use a powered hub / Y-cable.
- **Pi 3B/3B+:** the USB ports sit behind an on-board hub/Ethernet chip, so gadget mode is impossible. Use Ethernet or Wi-Fi.
- **armv6 boards (Zero / Zero W / Pi 1):** only 32-bit Pi OS. ZeroClaw has no prebuilt armv6 binary; PiNAS will flag the agent as unsupported (or offer a slow source build).

Want your board verified? Run `cargo run -p pinas-cli -- identify "<model string>"`, then open a "Board report" issue with the output of `cat /proc/device-tree/model` and `iw list`.

## Hardware Verification & Performance Budget (Phase 8)

| Board | OS Tested | Verified Paths | Status |
|---|---|---|---|
| **Pi Zero 2 W** | Debian 13 (trixie), aarch64 | USB (`10.55.0.1`), Wi-Fi LAN (`10.59.186.77`), Hotspot (`RP-Zero-AP` `192.168.4.1`), ZeroClaw `0.9.1` ACP | Verified |
| Pi Zero W | — | — | Pending hardware |
| Pi 3 B / B+ | — | — | Pending hardware |
| Pi 4 B | — | — | Pending hardware |
| Pi 5 | — | — | Pending hardware |

Observed runtime footprint (reference board & phone):
- **Pi Zero 2 W overhead:** `0` additional open listening ports; `~140 / 415 MiB` total OS RAM in use (`0` swap used) during idle SSH monitoring.
- **Android cold start (`moto_g35_5G`):** `946 ms` (debug build, including Android Keystore master-key unwrap and SQLite reopen).
- **Desktop target budget:** `< 2 s` cold start (release build).
