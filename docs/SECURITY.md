# Security Model & Audit Summary

PiNAS is designed so non-CLI users can manage Raspberry Pi hardware without weakening OS security or opening unnecessary network ports.

## Core Guarantees

1. **Zero `unsafe` Rust:** Workspace lints enforce `unsafe_code = "forbid"` across all crates (`crates/*`, `apps/pinas-cli`).
2. **Pure-Rust cryptography & transport:** `russh` + `rustls` + `ring` + `webpki-roots` only. `cargo-deny` (`deny.toml`) explicitly bans `openssl-sys` and `libssh2-sys` across all 7 target triples.
3. **Agentless, zero open ports:** Control commands, SFTP, PTY shell, telemetry, and ACP AI agent chat run inside authenticated SSH channels. No daemon needs to listen on the LAN.
4. **Trust-On-First-Use (TOFU) host key pinning:** First connection probes and displays the SSH SHA-256 fingerprint. Any subsequent key mismatch aborts connection with a clear warning.
5. **No secrets in SQLite or logs:**
   - SQLite stores only metadata and vault references (`vault_ref`).
   - **Desktop:** `OsKeyringVault` (Windows Credential Manager, macOS Keychain, Linux Secret Service).
   - **Android:** `EncryptedFileVault` (`AES-256-GCM`, `PNV1` envelope, atomic `0600` writes) wrapped by an **Android Keystore** master key (`pinas_vault_master_v1`). Plaintext keys never touch flash storage.
   - **iOS:** `IosKeychainVault` (`apple-native-keyring-store/protected`, local non-iCloud-synced Keychain).
   - `SecretRedactor` scrubs passwords, private keys, pairing tokens, and PINs from logs and audit history.
6. **Encrypted QR Device Pairing (`pinas-pair://v1/...`):**
   - Serializes device profile + endpoints + pinned host key + Ed25519 private key (**never** `sudo` passwords).
   - Encrypts with **AES-256-GCM** using a key derived from a fresh 6-digit PIN via **PBKDF2-HMAC-SHA256** (100,000 iterations, random 16-byte salt & 12-byte nonce).
   - Short TTL (default 5 min, clamped to `60..=900` seconds).
7. **Reversible & guarded destructive actions:**
   - High-risk network recipes arm a 3-minute `systemd-run` auto-rollback watchdog.
   - Storage formatting excludes system/boot disks (`mmcblk0`, `/`, `/boot*`), requires live serial/size verification, and demands typing the exact disk name.
   - SD-card flashing excludes system/boot drives via `verify_target_is_removable` and requires typing the target disk ID.
8. **Input validation & hostile-input testing:**
   - Strict allow-list validators reject shell metacharacters, path traversal, and invalid identifiers before composing remote commands (`validate_unit_name`, `validate_package_name`, `validate_hostname`, `validate_timezone`, `validate_wifi_country`, `validate_backup_name`, `validate_block_path`, `validate_mountpoint`, `validate_uuid`, `validate_share_name`).
   - Hostile/truncated/malformed parser tests run on every CI build across `control`, `storage`, `network`, and `pairing`.

## Supply Chain

Run locally before every release:

```bash
cargo deny check
cargo deny --config deny.toml --manifest-path apps/pinas-app/Cargo.toml check
```

## Reporting a Vulnerability

Please do **not** open a public issue with exploit details. Report suspected vulnerabilities privately to the repository maintainer via GitHub Security Advisories at <https://github.com/DuhItzAniket/PiNAS/security/advisories/new>.

## Pre-1.0 Audit Notes

- Verified `0` occurrences of `unsafe` across `crates/` and `apps/`.
- Removed a temporary test password literal from `crates/pinas-core/src/redact.rs` during the Phase 8 audit (replaced with synthetic placeholder data).
- Reminder for users/contributors: rotate any temporary passwords shared during initial hardware setup.
