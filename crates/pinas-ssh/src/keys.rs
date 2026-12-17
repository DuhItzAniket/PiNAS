//! Ed25519 SSH keypair generation and parsing.

use crate::client::SshError;
use rand::rng;
use russh::keys::{Algorithm, HashAlg, PrivateKey, ssh_key::LineEnding};
use zeroize::Zeroizing;

/// Newly generated per-device Ed25519 keypair.
pub struct GeneratedKeypair {
    /// OpenSSH-formatted private key (PEM), wrapped in [`Zeroizing`].
    pub private_pem: Zeroizing<String>,
    /// Single-line OpenSSH public key (`ssh-ed25519 AAAA... comment`).
    pub public_openssh: String,
    /// SHA256 fingerprint (`SHA256:...`).
    pub fingerprint: String,
}

impl std::fmt::Debug for GeneratedKeypair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedKeypair")
            .field("private_pem", &"[REDACTED]")
            .field("public_openssh", &self.public_openssh)
            .field("fingerprint", &self.fingerprint)
            .finish()
    }
}

/// Generate a fresh Ed25519 keypair with `comment` attached to the public key.
pub fn generate_ed25519_keypair(comment: &str) -> Result<GeneratedKeypair, SshError> {
    let mut rng = rng();
    let mut private =
        PrivateKey::random(&mut rng, Algorithm::Ed25519).map_err(|e| SshError::KeyError(e.to_string()))?;
    private.set_comment(comment);
    let private_pem = private.to_openssh(LineEnding::LF).map_err(|e| SshError::KeyError(e.to_string()))?;
    let public_openssh = private.public_key().to_openssh().map_err(|e| SshError::KeyError(e.to_string()))?;
    let fingerprint = private.public_key().fingerprint(HashAlg::Sha256).to_string();
    Ok(GeneratedKeypair { private_pem, public_openssh, fingerprint })
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::decode_secret_key;

    #[test]
    fn generates_valid_ed25519_keypair() {
        let kp = generate_ed25519_keypair("pinas-test").unwrap();
        assert!(kp.public_openssh.starts_with("ssh-ed25519 "));
        assert!(kp.public_openssh.ends_with(" pinas-test"));
        assert!(kp.fingerprint.starts_with("SHA256:"));
        assert!(kp.private_pem.contains("BEGIN OPENSSH PRIVATE KEY"));
        let decoded = decode_secret_key(&kp.private_pem, None).unwrap();
        assert_eq!(decoded.public_key().fingerprint(HashAlg::Sha256).to_string(), kp.fingerprint);
        assert!(format!("{kp:?}").contains("[REDACTED]"));
        assert!(!format!("{kp:?}").contains(&*kp.private_pem));
    }
}
