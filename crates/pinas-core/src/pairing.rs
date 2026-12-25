//! Encrypted, short-lived QR device pairing (`pinas-pair://v1/...`).
//!
//! Exports a saved device profile + endpoints + pinned host key + Ed25519 SSH
//! private key encrypted with AES-256-GCM under a key derived from a fresh
//! 6-digit PIN via PBKDF2-HMAC-SHA256 (100,000 iterations).

use crate::manager::{PiNasCore, map_store_err};
use base64::Engine as _;
use pinas_protocol::{
    AuthMethod, DeviceId, DeviceSummary, Endpoint, ErrorInfo, ErrorKind, PairingExport, PairingImportRequest,
};
use pinas_store::{SecretRef, StoredCredential, StoredDevice, now_rfc3339};
use qrcodegen::{QrCode, QrCodeEcc};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::pbkdf2;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;
use zeroize::{Zeroize as _, Zeroizing};

const TOKEN_PREFIX: &str = "pinas-pair://v1/";
const PBKDF2_ITERS: u32 = 100_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;

#[derive(Serialize, Deserialize)]
struct PairingPayload {
    v: u8,
    expires_at_unix: u64,
    name: String,
    board_id: Option<String>,
    os_release: Option<String>,
    arch: Option<String>,
    hostname: String,
    username: String,
    endpoints: Vec<Endpoint>,
    host_key_alg: Option<String>,
    host_key_sha256: Option<String>,
    private_key_pem: String,
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn derive_key(pin: &str, salt: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0u8; 32]);
    let iters = NonZeroU32::new(PBKDF2_ITERS).expect("non-zero iterations");
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, iters, salt, pin.as_bytes(), key.as_mut());
    key
}

fn generate_pin(rng: &SystemRandom) -> Result<String, ErrorInfo> {
    let mut raw = [0u8; 4];
    rng.fill(&mut raw)
        .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "CSPRNG failure generating PIN.", None))?;
    let val = u32::from_be_bytes(raw) % 1_000_000;
    Ok(format!("{val:06}"))
}

fn render_qr_svg(data: &str) -> String {
    let Ok(qr) = QrCode::encode_text(data, QrCodeEcc::Low) else {
        return String::new();
    };
    let border = 2i32;
    let size = qr.size();
    let total = size + border * 2;
    let mut d = String::with_capacity((size * size) as usize * 3);
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                d.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    format!(
        r##"<svg class="qr-svg" viewBox="0 0 {total} {total}" xmlns="http://www.w3.org/2000/svg" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="#ffffff"/><path d="{d}" fill="#111113"/></svg>"##
    )
}

impl PiNasCore {
    /// Export a saved device as an encrypted, short-lived pairing token + QR SVG + 6-digit PIN.
    pub fn export_pairing(&self, device_id: &DeviceId, ttl_secs: u64) -> Result<PairingExport, ErrorInfo> {
        let ttl = ttl_secs.clamp(60, 900);
        let dev = self
            .store
            .get_device(device_id)
            .map_err(map_store_err)?
            .ok_or_else(|| ErrorInfo::new(ErrorKind::InvalidInput, "Device not found.", None))?;
        let endpoints = self.store.list_endpoints(device_id).map_err(map_store_err)?;
        let cred = self.store.get_credential(device_id).map_err(map_store_err)?.ok_or_else(|| {
            ErrorInfo::new(ErrorKind::InvalidInput, "Device has no saved credentials.", None)
        })?;
        let host_key = self.store.get_host_key(device_id).map_err(map_store_err)?;

        let key_ref = SecretRef::for_device(device_id, "ssh-key");
        let raw_pem = self
            .vault
            .get(&key_ref)
            .map_err(|e| {
                ErrorInfo::new(ErrorKind::Internal, format!("Could not read SSH key from vault: {e}"), None)
            })?
            .ok_or_else(|| {
                ErrorInfo::new(
                    ErrorKind::InvalidInput,
                    "SSH private key missing from vault.",
                    Some("Re-onboard this device before pairing it to another phone or PC."),
                )
            })?;
        let pem = String::from_utf8(raw_pem)
            .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "Corrupt SSH key encoding in vault.", None))?;
        self.redactor.register(&pem);

        let payload = PairingPayload {
            v: 1,
            expires_at_unix: unix_now() + ttl,
            name: dev.name.clone(),
            board_id: dev.board_id,
            os_release: dev.os_release,
            arch: dev.arch,
            hostname: dev.hostname,
            username: cred.username,
            endpoints,
            host_key_alg: host_key.as_ref().map(|h| h.algorithm.clone()),
            host_key_sha256: host_key.as_ref().map(|h| h.sha256_fingerprint.clone()),
            private_key_pem: pem,
        };

        let mut in_out = serde_json::to_vec(&payload).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Failed to encode pairing payload: {e}"), None)
        })?;

        let rng = SystemRandom::new();
        let pin = generate_pin(&rng)?;
        let mut salt = [0u8; SALT_LEN];
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rng.fill(&mut salt).map_err(|_| ErrorInfo::new(ErrorKind::Internal, "CSPRNG failure.", None))?;
        rng.fill(&mut nonce_bytes)
            .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "CSPRNG failure.", None))?;

        let key_bytes = derive_key(&pin, &salt);
        let unbound = UnboundKey::new(&AES_256_GCM, key_bytes.as_ref())
            .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "Cipher initialization failed.", None))?;
        let key = LessSafeKey::new(unbound);
        let seal_res = key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(TOKEN_PREFIX.as_bytes()),
            &mut in_out,
        );
        if seal_res.is_err() {
            in_out.zeroize();
            return Err(ErrorInfo::new(ErrorKind::Internal, "Failed to encrypt pairing bundle.", None));
        }

        let mut blob = Vec::with_capacity(SALT_LEN + NONCE_LEN + in_out.len());
        blob.extend_from_slice(&salt);
        blob.extend_from_slice(&nonce_bytes);
        blob.extend_from_slice(&in_out);
        let token =
            format!("{TOKEN_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(blob));
        let qr_svg = render_qr_svg(&token);

        self.redactor.register(&pin);
        self.redactor.register(&token);

        Ok(PairingExport { token, pin, qr_svg, expires_in_secs: ttl, device_name: dev.name })
    }

    /// Decrypt and import a paired device from a `pinas-pair://v1/...` token + 6-digit PIN.
    pub fn import_pairing(&self, req: PairingImportRequest) -> Result<DeviceSummary, ErrorInfo> {
        let trimmed_tok = req.token.trim();
        let trimmed_pin = req.pin.trim();
        self.redactor.register(trimmed_tok);
        self.redactor.register(trimmed_pin);

        let b64 = trimmed_tok.strip_prefix(TOKEN_PREFIX).ok_or_else(|| {
            ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Unrecognized pairing code format.",
                Some("Copy the full code starting with `pinas-pair://v1/`."),
            )
        })?;
        let blob = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|_| ErrorInfo::new(ErrorKind::InvalidInput, "Corrupted pairing code encoding.", None))?;
        let hdr_len = SALT_LEN + NONCE_LEN;
        if blob.len() <= hdr_len {
            return Err(ErrorInfo::new(ErrorKind::InvalidInput, "Pairing code is truncated.", None));
        }

        let salt = &blob[..SALT_LEN];
        let nonce_bytes: [u8; NONCE_LEN] = blob[SALT_LEN..hdr_len]
            .try_into()
            .map_err(|_| ErrorInfo::new(ErrorKind::InvalidInput, "Invalid pairing nonce.", None))?;
        let mut ct = blob[hdr_len..].to_vec();

        let key_bytes = derive_key(trimmed_pin, salt);
        let unbound = UnboundKey::new(&AES_256_GCM, key_bytes.as_ref())
            .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "Cipher initialization failed.", None))?;
        let key = LessSafeKey::new(unbound);
        let plaintext = key
            .open_in_place(
                Nonce::assume_unique_for_key(nonce_bytes),
                Aad::from(TOKEN_PREFIX.as_bytes()),
                &mut ct,
            )
            .map_err(|_| {
                ErrorInfo::new(
                    ErrorKind::AuthFailed,
                    "Invalid PIN or corrupted pairing code.",
                    Some("Check the 6-digit PIN shown on the exporting device."),
                )
            })?;

        let payload: PairingPayload = serde_json::from_slice(plaintext).map_err(|e| {
            ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid pairing payload: {e}"), None)
        })?;
        self.redactor.register(&payload.private_key_pem);

        if payload.v != 1 {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                format!("Unsupported pairing version: {}", payload.v),
                None,
            ));
        }
        if payload.expires_at_unix < unix_now() {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Pairing code has expired.",
                Some("Generate a new pairing code on the source device."),
            ));
        }

        let new_id = DeviceId(Uuid::new_v4());
        let key_ref = SecretRef::for_device(&new_id, "ssh-key");
        self.vault.set(&key_ref, payload.private_key_pem.as_bytes()).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Could not store SSH key in vault: {e}"), None)
        })?;

        let stored = StoredDevice {
            id: new_id,
            name: payload.name,
            board_id: payload.board_id,
            os_release: payload.os_release,
            arch: payload.arch,
            hostname: payload.hostname,
            created_at: now_rfc3339(),
            last_seen: None,
        };
        self.store.upsert_device(&stored).map_err(map_store_err)?;
        for ep in &payload.endpoints {
            self.store.add_endpoint(&new_id, ep).map_err(map_store_err)?;
        }
        let cred = StoredCredential {
            device_id: new_id,
            username: payload.username,
            auth_method: AuthMethod::Key,
            vault_ref: key_ref.0,
            sudo_password_stored: false,
        };
        self.store.set_credential(&cred).map_err(map_store_err)?;
        if let (Some(alg), Some(fp)) = (payload.host_key_alg, payload.host_key_sha256) {
            self.store.trust_host_key(&new_id, &alg, &fp).map_err(map_store_err)?;
        }

        let _ = self.store.append_audit(
            Some(&new_id),
            "pair_import",
            &self.redactor.scrub("import pairing token"),
            Some(0),
        );

        self.get_device(&new_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinas_protocol::EndpointKind;
    use pinas_store::{MemoryVault, Store};
    use std::sync::Arc;

    fn seed_core() -> (PiNasCore, DeviceId) {
        let store = Store::open_in_memory().unwrap();
        let vault = Arc::new(MemoryVault::default());
        let core = PiNasCore::with_store_and_vault(store, vault);
        let id = DeviceId(Uuid::new_v4());
        core.store()
            .upsert_device(&StoredDevice {
                id,
                name: "Bench Pi".into(),
                board_id: Some("pi-zero-2-w".into()),
                os_release: Some("Debian 13".into()),
                arch: Some("aarch64".into()),
                hostname: "RP".into(),
                created_at: now_rfc3339(),
                last_seen: None,
            })
            .unwrap();
        core.store()
            .add_endpoint(
                &id,
                &Endpoint { kind: EndpointKind::Lan, host: "10.59.186.77".into(), port: 22, priority: 20 },
            )
            .unwrap();
        core.store()
            .add_endpoint(
                &id,
                &Endpoint { kind: EndpointKind::Ap, host: "192.168.4.1".into(), port: 22, priority: 30 },
            )
            .unwrap();
        let kref = SecretRef::for_device(&id, "ssh-key");
        core.vault.set(&kref, b"FAKE-ED25519-PRIVATE-KEY-PEM").unwrap();
        core.store()
            .set_credential(&StoredCredential {
                device_id: id,
                username: "aniket".into(),
                auth_method: AuthMethod::Key,
                vault_ref: kref.0,
                sudo_password_stored: false,
            })
            .unwrap();
        core.store().trust_host_key(&id, "ssh-ed25519", "SHA256:abc123").unwrap();
        (core, id)
    }

    #[test]
    fn pairing_export_and_import_roundtrip() {
        let (src, src_id) = seed_core();
        let exported = src.export_pairing(&src_id, 300).unwrap();
        assert!(exported.token.starts_with(TOKEN_PREFIX));
        assert_eq!(exported.pin.len(), 6);
        assert!(exported.qr_svg.contains("<svg"));

        let dst = PiNasCore::with_store_and_vault(
            Store::open_in_memory().unwrap(),
            Arc::new(MemoryVault::default()),
        );
        let imported =
            dst.import_pairing(PairingImportRequest { token: exported.token, pin: exported.pin }).unwrap();
        assert_eq!(imported.name, "Bench Pi");
        assert_eq!(imported.username, "aniket");
        assert_eq!(imported.endpoints.len(), 2);
        assert_eq!(imported.host_key.as_deref(), Some("SHA256:abc123"));
        assert!(!imported.sudo_saved);

        let key_bytes = dst.vault.get(&SecretRef::for_device(&imported.id, "ssh-key")).unwrap().unwrap();
        assert_eq!(key_bytes, b"FAKE-ED25519-PRIVATE-KEY-PEM");
    }

    #[test]
    fn pairing_wrong_pin_rejected() {
        let (src, src_id) = seed_core();
        let exported = src.export_pairing(&src_id, 300).unwrap();
        let wrong_pin = if exported.pin == "000000" { "111111" } else { "000000" };
        let err = src
            .import_pairing(PairingImportRequest { token: exported.token, pin: wrong_pin.into() })
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::AuthFailed);
    }

    #[test]
    fn pairing_expired_token_rejected() {
        let rng = SystemRandom::new();
        let pin = "123456";
        let mut salt = [0u8; SALT_LEN];
        let mut nonce = [0u8; NONCE_LEN];
        rng.fill(&mut salt).unwrap();
        rng.fill(&mut nonce).unwrap();
        let payload = PairingPayload {
            v: 1,
            expires_at_unix: unix_now().saturating_sub(10),
            name: "Old".into(),
            board_id: None,
            os_release: None,
            arch: None,
            hostname: "old".into(),
            username: "pi".into(),
            endpoints: vec![],
            host_key_alg: None,
            host_key_sha256: None,
            private_key_pem: "PEM".into(),
        };
        let mut buf = serde_json::to_vec(&payload).unwrap();
        let k = derive_key(pin, &salt);
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, k.as_ref()).unwrap());
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(TOKEN_PREFIX.as_bytes()),
            &mut buf,
        )
        .unwrap();
        let mut blob = Vec::new();
        blob.extend_from_slice(&salt);
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&buf);
        let token =
            format!("{TOKEN_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(blob));

        let core = PiNasCore::with_store_and_vault(
            Store::open_in_memory().unwrap(),
            Arc::new(MemoryVault::default()),
        );
        let err = core.import_pairing(PairingImportRequest { token, pin: pin.into() }).unwrap_err();
        assert!(err.message.contains("expired"));
    }

    #[test]
    fn pairing_debug_redacts_secrets() {
        let exp = PairingExport {
            token: "pinas-pair://v1/SECRET".into(),
            pin: "987654".into(),
            qr_svg: "<svg/>".into(),
            expires_in_secs: 300,
            device_name: "Pi".into(),
        };
        let dbg = format!("{exp:?}");
        assert!(!dbg.contains("SECRET"));
        assert!(!dbg.contains("987654"));
        assert!(dbg.contains("[REDACTED]"));

        let req = PairingImportRequest { token: "pinas-pair://v1/SECRET".into(), pin: "987654".into() };
        let rdbg = format!("{req:?}");
        assert!(!rdbg.contains("SECRET"));
        assert!(!rdbg.contains("987654"));
    }

    #[test]
    fn pairing_rejects_malformed_and_tampered_tokens() {
        let (src, src_id) = seed_core();
        for bad in ["", "wrong-prefix://abc", "pinas-pair://v1/!!!", "pinas-pair://v1/AAAA"] {
            let err = src.import_pairing(PairingImportRequest { token: bad.into(), pin: "123456".into() });
            assert!(err.is_err(), "expected error for malformed token {bad:?}");
        }
        let exported = src.export_pairing(&src_id, 300).unwrap();
        let mut bytes: Vec<u8> = exported.token.bytes().collect();
        if let Some(last) = bytes.last_mut() {
            *last = if *last == b'A' { b'B' } else { b'A' };
        }
        let tampered = String::from_utf8(bytes).unwrap();
        let err =
            src.import_pairing(PairingImportRequest { token: tampered, pin: exported.pin }).unwrap_err();
        assert_eq!(err.kind, ErrorKind::AuthFailed);
    }
}
