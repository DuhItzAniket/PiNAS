# Releasing & Code Signing

PiNAS release automation lives in [`.github/workflows/release.yml`](../.github/workflows/release.yml). It **always creates a draft release** so a maintainer can inspect artifacts, checksums, and release notes before publishing.

## 1. Trigger a Draft Release

1. Update version numbers in `Cargo.toml`, `apps/pinas-app/Cargo.toml`, `apps/pinas-app/src-tauri/Cargo.toml`, `apps/pinas-app/src-tauri/tauri.conf.json`, and `CHANGELOG.md`.
2. Verify local checks pass:
   ```bash
   cargo fmt --all --check
   cargo fmt --manifest-path apps/pinas-app/Cargo.toml --all --check
   RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets
   RUSTFLAGS="-D warnings" cargo test --workspace
   cargo clippy --manifest-path apps/pinas-app/Cargo.toml -p pinas-ui --target wasm32-unknown-unknown -- -D warnings
   cargo test --manifest-path apps/pinas-app/Cargo.toml
   cargo deny check
   cargo deny --config deny.toml --manifest-path apps/pinas-app/Cargo.toml check
   ```
3. Run the **Release (Draft)** workflow via `workflow_dispatch` (input `v1.0.0`) or push a `v1.0.0` tag.
4. Download artifacts from the draft release, verify `SHA256SUMS.txt`, test installers, edit release notes, and manually click **Publish release** on GitHub when ready.

## 2. Optional Signing Secrets

The workflow builds cleanly even when signing secrets are not yet configured. Add these GitHub Actions secrets when ready for signed public distribution:

| Platform | Secret(s) | Notes |
|---|---|---|
| **Tauri Updater** | `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Generates `.sig` files for signed auto-updates. |
| **macOS** | `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | Developer ID signing + notarization. |
| **Windows** | `WINDOWS_CERT_BASE64`, `WINDOWS_CERT_PASSWORD` | Authenticode EV/OV certificate (configure in `tauri.conf.json` `bundle.windows.certificateThumbprint`). |
| **Android** | Upload keystore (`keystore.jks`, alias & passwords) | Store outside Git; configure Play App Signing for Internal/Production tracks. |
| **iOS** | Apple Developer Team ID, distribution certificate & provisioning profile | Build & upload to TestFlight from macOS + Xcode. |

## 3. Reproducible Verification

Every release publishes `SHA256SUMS.txt`. Users can verify downloads with:

```bash
sha256sum -c SHA256SUMS.txt   # Linux / macOS
Get-FileHash <file> -Algorithm SHA256   # Windows PowerShell
```
