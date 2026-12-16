//! PiNAS image flashing (Phase 6, desktop only).
//!
//! Planned pipeline: OS catalog → download + SHA256 verify → removable-disk
//! selection → elevated raw write → read-back verify → write cloud-init
//! `user-data` / `network-config` / `meta-data` to the FAT boot partition.
//!
//! Until then this crate only exposes platform support detection plus the
//! cloud-init `meta-data` builder, which needs no I/O.

/// Whether this build can flash SD cards (desktop operating systems only).
pub const fn is_supported_platform() -> bool {
    cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux")) && !cfg!(target_os = "android")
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
