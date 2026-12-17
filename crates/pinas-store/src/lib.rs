//! PiNAS persistence: SQLite device store and platform secret vault.
//!
//! - **Device store** ([`Store`]): SQLite schema v1 (`devices`, `endpoints`,
//!   `credentials`, `host_keys`, `audit_events`).
//! - **Secret vault** ([`SecretVault`]): SSH private keys, sudo passwords and
//!   API keys stored in the OS keychain (`OsKeyringVault` on desktop). Secrets
//!   are never written to SQLite.

pub mod db;
pub mod vault;

pub use db::{Store, StoreError, StoredCredential, StoredDevice, StoredHostKey, now_rfc3339};
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub use vault::OsKeyringVault;
pub use vault::{MemoryVault, SecretRef, SecretVault, VaultError, default_vault};
