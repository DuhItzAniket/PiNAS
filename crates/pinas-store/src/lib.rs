//! PiNAS persistence: SQLite device store and platform secret vault.
//!
//! - **Device store** ([`Store`]): SQLite schema v2 (`devices`, `endpoints`,
//!   `credentials`, `host_keys`, `audit_events`, `agent_profiles`).
//! - **Secret vault** ([`SecretVault`]): SSH private keys, sudo passwords and
//!   API keys stored in the OS keychain (`OsKeyringVault` on desktop,
//!   `IosKeychainVault` on iOS, `EncryptedFileVault` wrapped by Android Keystore
//!   on Android). Secrets are never written to SQLite.

pub mod db;
pub mod vault;

pub use db::{Store, StoreError, StoredCredential, StoredDevice, StoredHostKey, now_rfc3339};
#[cfg(target_os = "ios")]
pub use vault::IosKeychainVault;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub use vault::OsKeyringVault;
pub use vault::{EncryptedFileVault, MemoryVault, SecretRef, SecretVault, VaultError, default_vault};
