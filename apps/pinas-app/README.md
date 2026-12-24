# pinas-app: the PiNAS GUI (Tauri 2 + Leptos)

One codebase for **Windows, macOS, Linux, Android and iOS**.

```
apps/pinas-app/
├── Cargo.toml            # pinas-ui: Leptos frontend (wasm32) + workspace root for the app
├── Trunk.toml, index.html, styles.css, public/
├── src/                  # UI: app shell, pages, typed IPC (ipc.rs), theme
├── app-icon.png          # source for `cargo tauri icon`
└── src-tauri/            # pinas-app: Tauri backend → pinas-core
    ├── tauri.conf.json, capabilities/, icons/
    ├── gen/android/      # generated Android Studio project (committed)
    └── src/              # lib.rs (builder), commands.rs (typed commands)
```

UI and backend share every payload type through [`pinas-protocol`](../../crates/pinas-protocol). The UI calls `ipc::invoke::<Args, Ret>("command", &args)`, and the backend's `#[tauri::command]` returns the same Rust types.

## Prerequisites

| For | Install |
|---|---|
| All | Rust stable, `rustup target add wasm32-unknown-unknown`, `cargo install --locked trunk tauri-cli` |
| Windows | Microsoft Edge WebView2 (preinstalled on Windows 10/11), MSVC build tools |
| Linux | `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libxdo-dev` |
| macOS | Xcode command-line tools |
| Android | Android SDK + NDK (r28), **JDK 17–21** (`JAVA_HOME`), `ANDROID_HOME`, `NDK_HOME`, `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android` |
| iOS | macOS + Xcode, `rustup target add aarch64-apple-ios aarch64-apple-ios-sim` |

## Develop

```bash
cd apps/pinas-app
cargo tauri dev                 # desktop app with hot-reload of the UI
trunk serve                     # UI only, in a browser (backend calls show a friendly banner)
cargo test -p pinas-app         # backend command tests
```

## Build

```bash
cargo tauri build                                        # desktop installers (MSI/NSIS, DMG, AppImage/deb/rpm)
cargo tauri build --debug --no-bundle                    # quick desktop build, no installer
cargo tauri android build --debug --apk --target aarch64 # Android debug APK
cargo tauri android dev                                  # run on a connected phone / emulator
cargo tauri ios init && cargo tauri ios build --target aarch64-sim   # iOS simulator (macOS only)
```

On Windows, PowerShell example for Android:

```powershell
$env:JAVA_HOME = "$env:USERPROFILE\.jdks\jdk21"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:NDK_HOME = "$env:ANDROID_HOME\ndk\28.2.13676358"
cargo tauri android build --debug --apk --target aarch64
```

## Status (Phases 2–7: Control, Network/Recipes, Pluggable Agents, NAS, Flash SD & Mobile)

- Minimal hardware-console UI with monochrome SVG icons, context-aware Help drawer, light & dark themes (with Android system bar contrast sync), Android Keystore vault, mDNS `MulticastLock`, encrypted QR pairing, hotspot helper, expanded touch terminal bar, and background-paused telemetry
- See [`docs/MOBILE.md`](../../docs/MOBILE.md) for Android, iOS, pairing, and store-readiness details
- **Devices**: real SQLite (schema v2) + OS keychain persistence, Connect / Disconnect / Remove actions, onboarding empty state
- **4-step Add-Device Wizard**: board picker → flashed check → live USB/mDNS/hostname discovery → TOFU fingerprint check & Ed25519 key onboarding
- **Device Detail**:
  - **Dashboard**: live CPU & temperature SVG sparklines, RAM/swap/disk/network cards, `vcgencmd` throttling/power warnings, 3s auto-refresh, reboot/shutdown with reconnect polling, hardware inventory, and endpoint priority manager
  - **Network**: USB gadget status, saved Wi-Fi profiles, Wi-Fi scanner/safe connect (`wifi-client`), and active Hotspot card with inline SVG QR code (`qrcodegen`)
  - **Storage**: `lsblk` disks/partitions (system disk protected), guarded Format Drive drawer, persistent `nofail` UUID mounts, SMART health check, Samba/Time Machine share creation (`\\host\share` / `smb://host/share`), and NFS exports
  - **Agent**: per-device pluggable AI profile selector/editor (`ZeroClaw`, `Generic ACP`, `Ollama`, `OpenAI-Compatible API`, `Custom CLI`), live Test Connection probe (zero open ports for ACP), ZeroClaw status, and unified Chat UI
  - **Services**, **Packages**, **Files** (SFTP + editor), **Logs** (`journalctl`), **System** (`config.txt` backups + OS settings), **Terminal** (`xterm.js`), **Recipes** (live `check`, typed forms, Apply/Rollback), and **Activity** (redacted audit log)
- **AI Agents & Boards**: preset browser ([ADR-0004](../../docs/adr/0004-pluggable-agent-backends.md)) and embedded capability matrix
- Next (Phase 6): Flash & provisioning (OS catalog, elevated SD writer, cloud-init)
