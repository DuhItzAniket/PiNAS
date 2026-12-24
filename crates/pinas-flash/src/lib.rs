//! PiNAS SD-card flashing and cloud-init pre-configuration (Phase 6, desktop only).
//!
//! Pure-Rust pipeline: official OS catalog (`rustls` + `ring`) → removable-disk
//! enumeration with hard non-removable guard → `.xz` decompression (`lzma-rs`) +
//! SHA-256 verification (`ring`) → cloud-init `meta-data` / `user-data` /
//! `network-config` + optional USB gadget `config.txt` setup.

pub mod catalog;
pub mod cloud_init;
pub mod disks;
pub mod writer;

use pinas_protocol::FlashSupportInfo;

/// Errors returned by `pinas-flash`.
#[derive(Debug, thiserror::Error)]
pub enum FlashError {
    /// Invalid user parameter.
    #[error("{0}")]
    InvalidInput(String),
    /// Safety guard refused the requested target disk.
    #[error("Safety check refused target: {0}")]
    Refused(String),
    /// SHA-256 checksum mismatch after write.
    #[error("Verification failed: {0}")]
    VerifyFailed(String),
    /// Filesystem or network error.
    #[error("{0}")]
    Io(String),
}

/// Whether this build can flash SD cards (desktop operating systems only).
pub const fn is_supported_platform() -> bool {
    cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux")) && !cfg!(target_os = "android")
}

/// Platform capability summary surfaced to the UI.
pub fn platform_support_info() -> FlashSupportInfo {
    let supported = is_supported_platform();
    let platform = std::env::consts::OS.to_owned();
    let reason = if supported {
        None
    } else {
        Some("Direct SD-card flashing is available on Windows, macOS, and Linux desktops. On mobile, connect to your Pi over Wi-Fi or its hotspot.".into())
    };
    FlashSupportInfo { supported, platform, reason }
}

/// Build a cloud-init NoCloud `meta-data` document.
pub fn cloud_init_meta_data(instance_id: &str, hostname: &str) -> String {
    format!("instance-id: {instance_id}\nlocal-hostname: {hostname}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_supported() {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        assert!(is_supported_platform());
    }

    #[test]
    fn meta_data() {
        assert_eq!(cloud_init_meta_data("pinas-1", "RP"), "instance-id: pinas-1\nlocal-hostname: RP\n");
    }
}
