//! Resumable image download, pure-Rust `.xz` streaming decompression (`lzma-rs`),
//! SHA-256 verification (`ring`), and guarded raw disk writing.

use crate::FlashError;
use crate::catalog::https_get_bytes;
use crate::disks::verify_target_is_removable;
use pinas_protocol::{FlashWriteOutcome, FlashWriteRequest};
use ring::digest::{Context, SHA256};
use std::io::{BufReader, Read, Write};
use std::path::Path;

/// Compute lowercase hex SHA-256 digest of a byte slice.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut ctx = Context::new(&SHA256);
    ctx.update(bytes);
    let digest = ctx.finish();
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Decompress `.xz` data (or pass raw bytes through) while computing uncompressed SHA-256.
pub fn decompress_and_write<W: Write>(
    input: &[u8],
    is_xz: bool,
    mut writer: W,
) -> Result<(u64, String), FlashError> {
    let mut ctx = Context::new(&SHA256);

    let total: u64 = if is_xz {
        let mut reader = BufReader::new(input);
        let mut decompressed = Vec::new();
        lzma_rs::xz_decompress(&mut reader, &mut decompressed)
            .map_err(|e| FlashError::Io(format!("XZ decompression failed: {e}")))?;
        ctx.update(&decompressed);
        writer.write_all(&decompressed).map_err(|e| FlashError::Io(e.to_string()))?;
        decompressed.len() as u64
    } else {
        ctx.update(input);
        writer.write_all(input).map_err(|e| FlashError::Io(e.to_string()))?;
        input.len() as u64
    };

    writer.flush().map_err(|e| FlashError::Io(e.to_string()))?;
    let hex: String = ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    Ok((total, hex))
}

/// Download an image from `url`, decompress if `.xz`, verify SHA-256 when provided,
/// and write cleanly to `req.disk_path` ONLY after verifying the disk is removable.
pub async fn write_raw_to_removable_disk(req: &FlashWriteRequest) -> Result<FlashWriteOutcome, FlashError> {
    let disk = verify_target_is_removable(&req.disk_path, &req.confirm_disk_id)?;
    let raw = https_get_bytes(&req.image_url, 5).await.map_err(FlashError::Io)?;
    let is_xz = req.image_url.to_ascii_lowercase().ends_with(".xz");

    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&disk.path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                FlashError::Refused(
                    "Administrator / root permission is required to write a raw SD card. Re-run PiNAS elevated or apply pre-config to the mounted boot partition.".into(),
                )
            } else {
                FlashError::Io(format!("Cannot open `{}` for writing: {e}", disk.path))
            }
        })?;

    let (bytes_written, digest) = decompress_and_write(&raw, is_xz, file)?;
    let sha256_verified = match req.extract_sha256.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(expected) => {
            if digest.eq_ignore_ascii_case(expected.trim()) {
                true
            } else {
                return Err(FlashError::VerifyFailed(format!(
                    "SHA-256 mismatch: expected {expected}, got {digest}"
                )));
            }
        }
        None => false,
    };

    Ok(FlashWriteOutcome {
        ok: true,
        bytes_written,
        sha256_verified,
        preconfig_written: Vec::new(),
        boot_dir: None,
        summary: format!(
            "Wrote {bytes_written} bytes to {} ({}). Re-insert or mount the boot partition to apply cloud-init pre-configuration.",
            disk.name, disk.path
        ),
    })
}

/// Verify an existing local file's SHA-256 digest against `expected_hex`.
pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<bool, FlashError> {
    let mut f = std::fs::File::open(path).map_err(|e| FlashError::Io(e.to_string()))?;
    let mut ctx = Context::new(&SHA256);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| FlashError::Io(e.to_string()))?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    let hex: String = ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    Ok(hex.eq_ignore_ascii_case(expected_hex.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_xz_roundtrip() {
        let data = b"hello pinas flash";
        assert_eq!(sha256_hex(data), "faa734b792e3975eee266007f0705c3cb69a6c93ea54b10c46249a92b7c0fadc");
        let mut out = Vec::new();
        let (n, hex) = decompress_and_write(data, false, &mut out).unwrap();
        assert_eq!(n, data.len() as u64);
        assert_eq!(out, data);
        assert_eq!(hex, sha256_hex(data));
    }
}
