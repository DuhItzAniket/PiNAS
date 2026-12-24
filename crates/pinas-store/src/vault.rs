//! Secret storage abstraction and platform backends.

use base64::Engine as _;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

const VAULT_MAGIC: &[u8; 4] = b"PNV1";
const NONCE_LEN: usize = 12;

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

/// AES-256-GCM encrypted file vault.
///
/// Used on Android (where the 32-byte master key is unwrapped in memory by
/// Android Keystore and injected via `PINAS_ANDROID_VAULT_KEY`) and testable
/// directly on every platform.
///
/// File envelope format: `b"PNV1" || nonce(12) || ciphertext_with_tag`.
pub struct EncryptedFileVault {
    path: PathBuf,
    key: Zeroizing<[u8; 32]>,
    inner: Mutex<HashMap<SecretRef, Vec<u8>>>,
}

impl std::fmt::Debug for EncryptedFileVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptedFileVault").field("path", &self.path).finish_non_exhaustive()
    }
}

impl EncryptedFileVault {
    /// Open (or initialize) an encrypted vault at `path` using a 32-byte AES-256 master key.
    pub fn open(path: impl Into<PathBuf>, master_key: [u8; 32]) -> Result<Self, VaultError> {
        let path = path.into();
        let key = Zeroizing::new(master_key);
        let entries = if path.exists() {
            let bytes = std::fs::read(&path).map_err(|e| VaultError::Backend(e.to_string()))?;
            decrypt_entries(&bytes, &key)?
        } else {
            HashMap::new()
        };
        Ok(Self { path, key, inner: Mutex::new(entries) })
    }

    /// Open using a base64-encoded 32-byte key supplied via environment variable `env_var`.
    pub fn open_with_env_key(path: impl Into<PathBuf>, env_var: &str) -> Result<Self, VaultError> {
        let raw = std::env::var(env_var)
            .map_err(|_| VaultError::Unavailable(format!("environment variable `{env_var}` not set")))?;
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(raw.trim())
            .map_err(|e| VaultError::Backend(format!("invalid base64 vault key: {e}")))?;
        let key: [u8; 32] = decoded
            .try_into()
            .map_err(|_| VaultError::Backend("vault key must be exactly 32 bytes".to_owned()))?;
        Self::open(path, key)
    }

    fn persist_locked(&self, map: &HashMap<SecretRef, Vec<u8>>) -> Result<(), VaultError> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| VaultError::Backend(e.to_string()))?;
        }
        let encrypted = encrypt_entries(map, &self.key)?;
        write_atomic_private(&self.path, &encrypted)
    }
}

impl SecretVault for EncryptedFileVault {
    fn set(&self, key: &SecretRef, secret: &[u8]) -> Result<(), VaultError> {
        let mut map = self.inner.lock().map_err(|e| VaultError::Backend(e.to_string()))?;
        let prev = map.insert(key.clone(), secret.to_vec());
        if let Err(err) = self.persist_locked(&map) {
            match prev {
                Some(old) => {
                    map.insert(key.clone(), old);
                }
                None => {
                    map.remove(key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    fn get(&self, key: &SecretRef) -> Result<Option<Vec<u8>>, VaultError> {
        let map = self.inner.lock().map_err(|e| VaultError::Backend(e.to_string()))?;
        Ok(map.get(key).cloned())
    }

    fn delete(&self, key: &SecretRef) -> Result<(), VaultError> {
        let mut map = self.inner.lock().map_err(|e| VaultError::Backend(e.to_string()))?;
        let prev = map.remove(key);
        if prev.is_some()
            && let Err(err) = self.persist_locked(&map)
        {
            if let Some(old) = prev {
                map.insert(key.clone(), old);
            }
            return Err(err);
        }
        Ok(())
    }
}

fn encrypt_entries(map: &HashMap<SecretRef, Vec<u8>>, master_key: &[u8; 32]) -> Result<Vec<u8>, VaultError> {
    let serialized_map: BTreeMap<&str, String> = map
        .iter()
        .map(|(k, v)| (k.0.as_str(), base64::engine::general_purpose::STANDARD.encode(v)))
        .collect();
    let mut in_out = serde_json::to_vec(&serialized_map).map_err(|e| VaultError::Backend(e.to_string()))?;

    let rng = SystemRandom::new();
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rng.fill(&mut nonce_bytes).map_err(|_| VaultError::Backend("CSPRNG failure".to_owned()))?;
    let unbound = UnboundKey::new(&AES_256_GCM, master_key)
        .map_err(|_| VaultError::Backend("invalid vault key".to_owned()))?;
    let key = LessSafeKey::new(unbound);
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::from(VAULT_MAGIC),
        &mut in_out,
    )
    .map_err(|_| VaultError::Backend("vault encryption failed".to_owned()))?;

    let mut out = Vec::with_capacity(VAULT_MAGIC.len() + NONCE_LEN + in_out.len());
    out.extend_from_slice(VAULT_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&in_out);
    Ok(out)
}

fn decrypt_entries(bytes: &[u8], master_key: &[u8; 32]) -> Result<HashMap<SecretRef, Vec<u8>>, VaultError> {
    let header_len = VAULT_MAGIC.len() + NONCE_LEN;
    if bytes.len() < header_len || &bytes[..VAULT_MAGIC.len()] != VAULT_MAGIC {
        return Err(VaultError::Backend("corrupt encrypted vault header".to_owned()));
    }
    let nonce_bytes: [u8; NONCE_LEN] = bytes[VAULT_MAGIC.len()..header_len]
        .try_into()
        .map_err(|_| VaultError::Backend("invalid vault nonce".to_owned()))?;
    let mut buf = bytes[header_len..].to_vec();
    let unbound = UnboundKey::new(&AES_256_GCM, master_key)
        .map_err(|_| VaultError::Backend("invalid vault key".to_owned()))?;
    let key = LessSafeKey::new(unbound);
    let plaintext = key
        .open_in_place(Nonce::assume_unique_for_key(nonce_bytes), Aad::from(VAULT_MAGIC), &mut buf)
        .map_err(|_| {
            VaultError::Backend("vault decryption failed (wrong key or tampered file)".to_owned())
        })?;
    let decoded_map: BTreeMap<String, String> = serde_json::from_slice(plaintext)
        .map_err(|e| VaultError::Backend(format!("corrupt vault payload: {e}")))?;

    let mut out = HashMap::with_capacity(decoded_map.len());
    for (k, v_b64) in decoded_map {
        let secret = base64::engine::general_purpose::STANDARD
            .decode(v_b64)
            .map_err(|e| VaultError::Backend(format!("corrupt secret encoding: {e}")))?;
        out.insert(SecretRef(k), secret);
    }
    Ok(out)
}

fn write_atomic_private(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    let tmp = path.with_extension("enc.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| VaultError::Backend(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        VaultError::Backend(e.to_string())
    })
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
        let encoded = base64::engine::general_purpose::STANDARD.encode(secret);
        self.entry(key)?.set_password(&encoded).map_err(|e| VaultError::Backend(e.to_string()))
    }

    fn get(&self, key: &SecretRef) -> Result<Option<Vec<u8>>, VaultError> {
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

/// iOS Protected Data Keychain backend backed by `apple-native-keyring-store`.
#[cfg(target_os = "ios")]
pub struct IosKeychainVault {
    service: String,
    store: Arc<apple_native_keyring_store::protected::Store>,
}

#[cfg(target_os = "ios")]
impl std::fmt::Debug for IosKeychainVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IosKeychainVault").field("service", &self.service).finish()
    }
}

#[cfg(target_os = "ios")]
impl IosKeychainVault {
    /// Initialize the default local (non-iCloud-synced) iOS Keychain store.
    pub fn try_default() -> Result<Self, VaultError> {
        let store = apple_native_keyring_store::protected::Store::new()
            .map_err(|e| VaultError::Unavailable(e.to_string()))?;
        Ok(Self { service: "io.github.duhitzaniket.pinas".to_owned(), store })
    }

    fn entry(&self, key: &SecretRef) -> Result<keyring_core::Entry, VaultError> {
        use keyring_core::api::CredentialStoreApi as _;
        self.store.build(&self.service, &key.0, None).map_err(|e| VaultError::Unavailable(e.to_string()))
    }
}

#[cfg(target_os = "ios")]
impl SecretVault for IosKeychainVault {
    fn set(&self, key: &SecretRef, secret: &[u8]) -> Result<(), VaultError> {
        let encoded = base64::engine::general_purpose::STANDARD.encode(secret);
        self.entry(key)?.set_password(&encoded).map_err(|e| VaultError::Backend(e.to_string()))
    }

    fn get(&self, key: &SecretRef) -> Result<Option<Vec<u8>>, VaultError> {
        match self.entry(key)?.get_password() {
            Ok(encoded) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|e| VaultError::Backend(format!("corrupt secret encoding: {e}")))?;
                Ok(Some(bytes))
            }
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(VaultError::Backend(e.to_string())),
        }
    }

    fn delete(&self, key: &SecretRef) -> Result<(), VaultError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(VaultError::Backend(e.to_string())),
        }
    }
}

/// Default secret vault for the current platform.
///
/// - Desktop (Windows, macOS, Linux): [`OsKeyringVault`]
/// - iOS: [`IosKeychainVault`] (Protected Data Keychain)
/// - Android / other: [`MemoryVault`] fallback (the Android Tauri app constructs
///   [`EncryptedFileVault`] backed by Android Keystore in `init_core`).
pub fn default_vault() -> Arc<dyn SecretVault> {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        Arc::new(OsKeyringVault::default())
    }
    #[cfg(target_os = "ios")]
    {
        match IosKeychainVault::try_default() {
            Ok(v) => Arc::new(v),
            Err(err) => {
                tracing::warn!("iOS Keychain unavailable, falling back to memory vault: {err}");
                Arc::new(MemoryVault::default())
            }
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux", target_os = "ios")))]
    {
        Arc::new(MemoryVault::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_vault_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pinas-vault-{}-{}.enc", name, uuid::Uuid::new_v4()))
    }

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

    #[test]
    fn encrypted_file_vault_roundtrip_and_reopen() {
        let path = temp_vault_path("roundtrip");
        let key = [0x42u8; 32];
        let k1 = SecretRef("device/1/ssh-key".into());
        let k2 = SecretRef("device/1/sudo-pw".into());

        {
            let v = EncryptedFileVault::open(&path, key).unwrap();
            v.set(&k1, b"PRIVATE-KEY-PEM").unwrap();
            v.set(&k2, b"super-secret-pw").unwrap();
        }

        let raw = std::fs::read(&path).unwrap();
        assert!(raw.starts_with(VAULT_MAGIC));
        assert!(!String::from_utf8_lossy(&raw).contains("PRIVATE-KEY-PEM"));
        assert!(!String::from_utf8_lossy(&raw).contains("super-secret-pw"));

        let reopened = EncryptedFileVault::open(&path, key).unwrap();
        assert_eq!(reopened.get(&k1).unwrap().as_deref(), Some(&b"PRIVATE-KEY-PEM"[..]));
        assert_eq!(reopened.get(&k2).unwrap().as_deref(), Some(&b"super-secret-pw"[..]));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn encrypted_file_vault_wrong_key_fails() {
        let path = temp_vault_path("wrongkey");
        let k = SecretRef("device/1/ssh-key".into());
        let v = EncryptedFileVault::open(&path, [0x11u8; 32]).unwrap();
        v.set(&k, b"top-secret").unwrap();
        drop(v);

        let err = EncryptedFileVault::open(&path, [0x22u8; 32]).unwrap_err();
        assert!(err.to_string().contains("decryption failed"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn encrypted_file_vault_delete_persists() {
        let path = temp_vault_path("delete");
        let key = [0x77u8; 32];
        let k = SecretRef("device/1/ssh-key".into());
        let v = EncryptedFileVault::open(&path, key).unwrap();
        v.set(&k, b"value").unwrap();
        v.delete(&k).unwrap();
        drop(v);

        let reopened = EncryptedFileVault::open(&path, key).unwrap();
        assert_eq!(reopened.get(&k).unwrap(), None);
        let _ = std::fs::remove_file(&path);
    }
}
