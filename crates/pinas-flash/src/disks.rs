//! Removable SD-card / USB drive enumeration and strict non-removable write guard.

use crate::FlashError;
use pinas_protocol::RemovableDisk;
use serde::Deserialize;

const MIN_DISK_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB
const MAX_DISK_BYTES: u64 = 2 * 1024 * 1024 * 1024 * 1024; // 2 TiB

/// Enumerate removable SD / USB disks on the current desktop OS.
/// Never returns internal system/boot disks. Returns an empty list on mobile.
pub fn list_removable_disks() -> Result<Vec<RemovableDisk>, FlashError> {
    #[cfg(target_os = "windows")]
    {
        list_windows_disks()
    }
    #[cfg(target_os = "linux")]
    {
        list_linux_disks()
    }
    #[cfg(target_os = "macos")]
    {
        list_macos_disks()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Ok(Vec::new())
    }
}

/// Hard safety barrier: re-enumerates live removable disks and refuses any target
/// not present in the removable list or whose confirmation id does not match.
pub fn verify_target_is_removable(
    disk_path: &str,
    confirm_disk_id: &str,
) -> Result<RemovableDisk, FlashError> {
    let disks = list_removable_disks()?;
    let Some(disk) = disks.into_iter().find(|d| d.path == disk_path) else {
        return Err(FlashError::Refused(format!(
            "Target `{disk_path}` is not a currently attached removable SD/USB drive."
        )));
    };
    if confirm_disk_id.trim() != disk.id {
        return Err(FlashError::Refused(format!("Confirmation must exactly match `{}`.", disk.id)));
    }
    Ok(disk)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WinDisk {
    number: u32,
    #[serde(default)]
    friendly_name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    bus_type: String,
}

/// Parse PowerShell `Get-Disk | ConvertTo-Json -Compress` output (handles single object or array).
pub fn parse_windows_disks_json(raw: &str) -> Result<Vec<RemovableDisk>, serde_json::Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let items: Vec<WinDisk> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed)?
    } else {
        vec![serde_json::from_str(trimmed)?]
    };
    Ok(items
        .into_iter()
        .filter(|d| matches!(d.bus_type.as_str(), "USB" | "SD"))
        .filter(|d| (MIN_DISK_BYTES..=MAX_DISK_BYTES).contains(&d.size))
        .map(|d| RemovableDisk {
            id: format!("disk{}", d.number),
            path: format!(r"\\.\PhysicalDrive{}", d.number),
            name: d.friendly_name.trim().to_owned(),
            size_bytes: d.size,
            bus: d.bus_type,
            mountpoints: Vec::new(),
        })
        .collect())
}

#[cfg(target_os = "windows")]
fn list_windows_disks() -> Result<Vec<RemovableDisk>, FlashError> {
    let ps = "Get-Disk | Where-Object { ($_.BusType -in 'USB','SD') -and (-not $_.IsSystem) -and (-not $_.IsBoot) } | Select-Object Number,FriendlyName,Size,BusType | ConvertTo-Json -Compress";
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", ps])
        .output()
        .map_err(|e| FlashError::Io(e.to_string()))?;
    if !out.status.success() {
        return Err(FlashError::Io(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_windows_disks_json(&stdout).map_err(|e| FlashError::Io(format!("disk JSON parse failed: {e}")))
}

#[derive(Deserialize)]
struct LinuxLsblk {
    #[serde(default)]
    blockdevices: Vec<LinuxBlock>,
}

#[derive(Deserialize)]
struct LinuxBlock {
    name: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    tran: Option<String>,
    #[serde(default)]
    rm: Option<bool>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    mountpoint: Option<String>,
    #[serde(default)]
    children: Vec<LinuxBlock>,
}

/// Parse Linux `lsblk -J -b` keeping only removable USB/SD disks with no system mounts.
pub fn parse_linux_removable_json(raw: &str) -> Result<Vec<RemovableDisk>, serde_json::Error> {
    let parsed: LinuxLsblk = serde_json::from_str(raw.trim())?;
    let mut out = Vec::new();
    for b in parsed.blockdevices {
        if b.kind != "disk" || b.name.starts_with("loop") || b.name.starts_with("zram") {
            continue;
        }
        let size = b.size.unwrap_or(0);
        if !(MIN_DISK_BYTES..=MAX_DISK_BYTES).contains(&size) {
            continue;
        }
        let bus = b.tran.clone().unwrap_or_default();
        let is_rem = b.rm.unwrap_or(false) || matches!(bus.as_str(), "usb" | "sd");
        if !is_rem {
            continue;
        }
        let mut mounts = Vec::new();
        let mut is_sys = matches!(b.mountpoint.as_deref(), Some("/" | "/boot" | "/boot/firmware"));
        if let Some(ref m) = b.mountpoint {
            mounts.push(m.clone());
        }
        for c in b.children {
            if matches!(c.mountpoint.as_deref(), Some("/" | "/boot" | "/boot/firmware")) {
                is_sys = true;
            }
            if let Some(m) = c.mountpoint {
                mounts.push(m);
            }
        }
        if is_sys {
            continue;
        }
        out.push(RemovableDisk {
            path: b.path.unwrap_or_else(|| format!("/dev/{}", b.name)),
            id: b.name.clone(),
            name: b.model.unwrap_or(b.name).trim().to_owned(),
            size_bytes: size,
            bus: if bus.is_empty() { "removable".into() } else { bus },
            mountpoints: mounts,
        });
    }
    Ok(out)
}

#[cfg(target_os = "linux")]
fn list_linux_disks() -> Result<Vec<RemovableDisk>, FlashError> {
    let out = std::process::Command::new("lsblk")
        .args(["-J", "-b", "-o", "NAME,PATH,SIZE,TYPE,TRAN,RM,MODEL,MOUNTPOINT"])
        .output()
        .map_err(|e| FlashError::Io(e.to_string()))?;
    if !out.status.success() {
        return Err(FlashError::Io(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
    }
    parse_linux_removable_json(&String::from_utf8_lossy(&out.stdout))
        .map_err(|e| FlashError::Io(format!("lsblk JSON parse failed: {e}")))
}

#[cfg(target_os = "macos")]
fn list_macos_disks() -> Result<Vec<RemovableDisk>, FlashError> {
    let out = std::process::Command::new("diskutil")
        .args(["list", "external", "physical"])
        .output()
        .map_err(|e| FlashError::Io(e.to_string()))?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut disks = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("/dev/disk") {
            let id_num = rest.split_whitespace().next().unwrap_or("");
            if !id_num.is_empty() && id_num.chars().all(|c| c.is_ascii_digit()) {
                disks.push(RemovableDisk {
                    id: format!("disk{id_num}"),
                    path: format!("/dev/rdisk{id_num}"),
                    name: format!("External Disk {id_num}"),
                    size_bytes: 0,
                    bus: "USB/SD".into(),
                    mountpoints: Vec::new(),
                });
            }
        }
    }
    Ok(disks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_single_and_array_and_filters_system() {
        let single = r#"{"Number":2,"FriendlyName":"Generic SD Reader","Size":63864569856,"BusType":"SD"}"#;
        let d = parse_windows_disks_json(single).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].id, "disk2");
        assert_eq!(d[0].path, r"\\.\PhysicalDrive2");

        let nvme = r#"[{"Number":0,"FriendlyName":"Internal NVMe","Size":512110190592,"BusType":"NVMe"}]"#;
        assert!(parse_windows_disks_json(nvme).unwrap().is_empty());
        assert!(parse_windows_disks_json("").unwrap().is_empty());
    }

    #[test]
    fn parses_linux_and_excludes_root_disk() {
        let sample = r#"{
            "blockdevices": [
                {"name":"sda","path":"/dev/sda","size":63864569856,"type":"disk","tran":"usb","rm":true,"model":"SD Reader","mountpoint":null,"children":[]},
                {"name":"sdb","path":"/dev/sdb","size":128000000000,"type":"disk","tran":"usb","rm":true,"model":"OS Disk","mountpoint":null,"children":[{"name":"sdb1","mountpoint":"/"}]},
                {"name":"nvme0n1","path":"/dev/nvme0n1","size":512000000000,"type":"disk","tran":"nvme","rm":false,"model":"Internal","mountpoint":null}
            ]
        }"#;
        let disks = parse_linux_removable_json(sample).unwrap();
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].id, "sda");
    }
}
