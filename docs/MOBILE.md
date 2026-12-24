# Mobile Guide (Android & iOS)

PiNAS ships all Phase 1–5 features on Android and iOS (everything except desktop SD-card flashing).

## Android

- **Hardware-backed secret vault (`EncryptedFileVault`):** `MainActivity.kt` generates/unwraps a 32-byte master key inside **Android Keystore** (`AES/GCM/NoPadding`, alias `pinas_vault_master_v1`). The wrapped blob lives in private `SharedPreferences`; the unwrapped key is injected strictly into process memory via `Os.setenv("PINAS_ANDROID_VAULT_KEY", ...)` before Rust initializes `vault.enc`. Plaintext SSH private keys never touch flash storage.
- **mDNS discovery (`MulticastLock`):** `MainActivity.kt` acquires a non-reference-counted `WifiManager.MulticastLock` (`pinas-mdns`) in `onResume()` and releases it in `onPause()` / `onDestroy()`. `pinas-discovery` prefers resolved IPv4 addresses over `.local` hostnames so Android connects directly without libc mDNS lookup issues.
- **Edge-to-edge theme contrast:** `window.__PINAS_ANDROID__.setSystemBarTheme(isDark)` updates `WindowInsetsControllerCompat` status and navigation bar icon contrast whenever the user toggles light/dark mode.
- **Hotspot onboarding helper:** Wizard Step 3 (`Join Pi Hotspot`) calls `WifiNetworkSuggestion` (Android 10+ / API 29+) and opens the system Internet panel, then pre-fills `192.168.4.1` (`EndpointKind::Ap`).
- **Permissions (`AndroidManifest.xml`):** `INTERNET`, `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`.

### Experimental: Android USB OTG + ECM (Task 7.8)

USB gadget networking (`10.55.0.1` / `10.55.1.1`) works reliably on desktop OSes. On Android, USB OTG Ethernet depends on kernel `cdc_ether` / `rndis_host` support and OEM tethering policies, so direct Wi-Fi / hotspot onboarding remains the primary mobile transport.

## iOS

- **Keychain vault (`IosKeychainVault`):** `crates/pinas-store` uses `apple-native-keyring-store` (`protected` feature) backed by the local (non-iCloud-synced) iOS Protected Data Keychain.
- **Local network & Bonjour (`apps/pinas-app/src-tauri/Info.ios.plist`):** Declares `NSLocalNetworkUsageDescription` and `NSBonjourServices` (`_ssh._tcp`, `_workstation._tcp`).

## Encrypted QR Device Pairing

Move an onboarded Raspberry Pi from desktop/CLI to your phone without retyping SSH credentials:

1. **Export** on desktop (**Device → Pair**) or CLI (`pinas pair-export <device> [--ttl 300]`).
   - Serializes device metadata, endpoints, pinned host key, and Ed25519 private key.
   - Encrypts with **AES-256-GCM** using a key derived from a random 6-digit PIN via **PBKDF2-HMAC-SHA256** (100,000 iterations, random 16-byte salt & 12-byte nonce).
   - Default TTL is 5 minutes (clamped to `60..=900` seconds).
   - Encodes as `pinas-pair://v1/<base64url>` and renders a QR SVG.
2. **Import** on mobile (**Devices → Pair**) or CLI (`pinas pair-import --token <tok> --pin <pin>`).
   - Validates prefix, decrypts with the 6-digit PIN, checks expiration, stores the SSH key in the platform vault (Android Keystore / iOS Keychain), and pins the host key.
   - `sudo` passwords are **never** exported in pairing tokens.

## Mobile Terminal & Lifecycle

- **Touch keyboard bar:** `Ctrl+C`, `Ctrl+D`, `Tab`, `Esc`, arrow keys (`↑ ↓ ← →`), `|`, `/`, `~`, `Clear`, and `Reconnect`.
- **Background lifecycle:** Dashboard telemetry polling pauses automatically when `document.hidden` is true and resumes immediately on `visibilitychange`.

## Store Readiness Checklist (Task 7.9)

- [x] Adaptive launcher icons & monochrome UI assets
- [x] Local network / Bonjour privacy strings (`Info.ios.plist`)
- [x] Zero cleartext secret storage (Android Keystore / iOS Keychain)
- [ ] Play Store signing keystore, privacy policy URL, and store screenshots
- [ ] Apple Developer provisioning profile, TestFlight build, and App Store Connect privacy labels
