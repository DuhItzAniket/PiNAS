//! PiNAS persistence.
//!
//! - **Secret vault** ([`SecretVault`]): SSH private keys, sudo passwords and API
//!   keys. Backends: OS keychain via `keyring` (desktop, iOS) and Android Keystore
//!   (Tauri plugin). Secrets are never written to the SQLite database.
//! - **Device store** (Phase 1): SQLite schema described in `docs/ARCHITECTURE.md` §8.

use std::collections::HashMap;
use std::sync::Mutex;

/// Errors from a secret vault backend.
#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    /// The OS keychain / keystore is unavailable or locked.
    #[error("secret storage unavailable: {0}")]
    Unavailable(String),
    /// Backend-specific failure.
    #[error("secret storage error: {0}")]
    Backend(String),
}

/// Reference to a secret, e.g. `device/<uuid>/ssh-key`. Stored in the DB instead of the secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SecretRef(pub String);

impl SecretRef {
    /// Build a reference scoped to a device.
    pub fn for_device(device: &pinas_protocol::DeviceId, kind: &str) -> Self {
        Self(format!("device/{}/{kind}", device.0))
    }
}

/// Platform-agnostic secret storage.
pub trait SecretVault: Send + Sync {
    /// Store or replace a secret.
    fn set(&self, key: &SecretRef, secret: &[u8]) -> Result<(), VaultError>;
    /// Fetch a secret, `None` if absent.
    fn get(&self, key: &SecretRef) -> Result<Option<Vec<u8>>, VaultError>;
    /// Delete a secret (no error if absent).
    fn delete(&self, key: &SecretRef) -> Result<(), VaultError>;
}

/// In-memory vault for tests and the CLI's `--ephemeral` mode.
#[derive(Debug, Default)]
pub struct MemoryVault {
    inner: Mutex<HashMap<SecretRef, Vec<u8>>>,
}

impl SecretVault for MemoryVault {
    fn set(&self, key: &SecretRef, secret: &[u8]) -> Result<(), VaultError> {
        self.lock()?.insert(key.clone(), secret.to_vec());
        Ok(())
    }
    fn get(&self, key: &SecretRef) -> Result<Option<Vec<u8>>, VaultError> {
        Ok(self.lock()?.get(key).cloned())
    }
    fn delete(&self, key: &SecretRef) -> Result<(), VaultError> {
        self.lock()?.remove(key);
        Ok(())
    }
}

impl MemoryVault {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<SecretRef, Vec<u8>>>, VaultError> {
        self.inner.lock().map_err(|e| VaultError::Backend(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_vault_roundtrip() {
        let v = MemoryVault::default();
        let k = SecretRef("device/x/ssh-key".into());
        assert_eq!(v.get(&k).unwrap(), None);
        v.set(&k, b"secret").unwrap();
        assert_eq!(v.get(&k).unwrap().as_deref(), Some(&b"secret"[..]));
        v.delete(&k).unwrap();
        assert_eq!(v.get(&k).unwrap(), None);
    }
}
