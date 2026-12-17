//! Secret storage abstraction and platform backends.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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

/// Reference to a secret, e.g. `device/<uuid>/ssh-key`. Stored in SQLite instead of the secret.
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

/// Desktop OS keychain backend (Windows Credential Manager, macOS Keychain, Linux Secret Service).
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
#[derive(Debug, Clone)]
pub struct OsKeyringVault {
    service: String,
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl Default for OsKeyringVault {
    fn default() -> Self {
        Self { service: "io.github.duhitzaniket.pinas".to_owned() }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl OsKeyringVault {
    /// Create a keyring vault using a custom service identifier.
    pub fn new(service: impl Into<String>) -> Self {
        Self { service: service.into() }
    }

    fn entry(&self, key: &SecretRef) -> Result<keyring::Entry, VaultError> {
        keyring::Entry::new(&self.service, &key.0).map_err(|e| VaultError::Unavailable(e.to_string()))
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl SecretVault for OsKeyringVault {
    fn set(&self, key: &SecretRef, secret: &[u8]) -> Result<(), VaultError> {
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(secret);
        self.entry(key)?.set_password(&encoded).map_err(|e| VaultError::Backend(e.to_string()))
    }

    fn get(&self, key: &SecretRef) -> Result<Option<Vec<u8>>, VaultError> {
        use base64::Engine as _;
        match self.entry(key)?.get_password() {
            Ok(encoded) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|e| VaultError::Backend(format!("corrupt secret encoding: {e}")))?;
                Ok(Some(bytes))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(VaultError::Backend(e.to_string())),
        }
    }

    fn delete(&self, key: &SecretRef) -> Result<(), VaultError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(VaultError::Backend(e.to_string())),
        }
    }
}

/// Default secret vault for the current platform.
///
/// Uses the OS keychain on Windows, macOS and Linux. Mobile platforms fall back
/// to an in-memory vault until the Phase 7 Android Keystore / iOS Keychain
/// plugins are wired in.
pub fn default_vault() -> Arc<dyn SecretVault> {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        Arc::new(OsKeyringVault::default())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Arc::new(MemoryVault::default())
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
