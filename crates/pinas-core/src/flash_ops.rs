//! Phase 6 SD-card flashing & cloud-init provisioning facade on [`PiNasCore`].

use crate::PiNasCore;
use pinas_flash::{catalog, cloud_init, disks, platform_support_info, writer};
use pinas_protocol::{
    CloudInitBundle, ErrorInfo, ErrorKind, FlashSupportInfo, FlashWriteOutcome, FlashWriteRequest,
    OsImageEntry, PreconfigOptions, RemovableDisk,
};
use std::path::Path;

impl PiNasCore {
    /// Return whether direct SD-card flashing is supported on this platform.
    pub fn flash_support() -> FlashSupportInfo {
        platform_support_info()
    }

    /// Fetch official Raspberry Pi OS images filtered for `board_id` (offline fallback included).
    /// Returns `(entries, is_live)`.
    pub async fn flash_os_catalog(board_id: Option<&str>) -> (Vec<OsImageEntry>, bool) {
        catalog::fetch_os_catalog(board_id).await
    }

    /// Enumerate removable SD/USB drives (never includes internal system/boot disks).
    pub fn flash_removable_disks() -> Result<Vec<RemovableDisk>, ErrorInfo> {
        disks::list_removable_disks().map_err(|e| ErrorInfo::new(ErrorKind::Internal, e.to_string(), None))
    }

    /// Validate and preview the cloud-init NoCloud files generated for `opts`.
    pub fn flash_preview_cloud_init(opts: &PreconfigOptions) -> Result<CloudInitBundle, ErrorInfo> {
        cloud_init::build_cloud_init(opts)
            .map_err(|e| ErrorInfo::new(ErrorKind::InvalidInput, e.to_string(), None))
    }

    /// Write cloud-init NoCloud files (and optional `config.txt` USB gadget overlay) to `boot_dir`.
    pub fn flash_apply_preconfig(
        &self,
        boot_dir: &str,
        opts: &PreconfigOptions,
    ) -> Result<FlashWriteOutcome, ErrorInfo> {
        if let Some(ref pw) = opts.password {
            self.redactor.register(pw);
        }
        if let Some(ref wp) = opts.wifi_password {
            self.redactor.register(wp);
        }
        if let Some(ref hp) = opts.hotspot_password {
            self.redactor.register(hp);
        }
        let bundle = Self::flash_preview_cloud_init(opts)?;
        let written = cloud_init::apply_preconfig_to_boot_dir(Path::new(boot_dir.trim()), &bundle)
            .map_err(|e| ErrorInfo::new(ErrorKind::InvalidInput, e.to_string(), None))?;
        self.audit(None, "flash_preconfig", boot_dir.trim(), Some(0));
        Ok(FlashWriteOutcome {
            ok: true,
            bytes_written: 0,
            sha256_verified: false,
            summary: format!("Wrote {} file(s) to {boot_dir}: {}", written.len(), written.join(", ")),
            preconfig_written: written,
            boot_dir: Some(boot_dir.trim().to_owned()),
        })
    }

    /// Download, decompress, verify, and write an OS image to a confirmed removable drive.
    pub async fn flash_write_disk(&self, req: &FlashWriteRequest) -> Result<FlashWriteOutcome, ErrorInfo> {
        if !pinas_flash::is_supported_platform() {
            return Err(ErrorInfo::new(
                ErrorKind::Unsupported,
                "Direct SD-card flashing is only supported on desktop operating systems.",
                None,
            ));
        }
        let out = writer::write_raw_to_removable_disk(req).await.map_err(|e| {
            let kind = match e {
                pinas_flash::FlashError::InvalidInput(_) | pinas_flash::FlashError::Refused(_) => {
                    ErrorKind::InvalidInput
                }
                _ => ErrorKind::CommandFailed,
            };
            ErrorInfo::new(kind, e.to_string(), None)
        })?;
        self.audit(None, "flash_write_disk", &req.disk_path, Some(0));
        Ok(out)
    }
}
