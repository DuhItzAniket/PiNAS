//! Phase 5 NAS & Storage engine: `lsblk` disk discovery, strict safety validators,
//! guarded disk formatting, persistent `nofail` UUID mounts, Samba shares, and SMART health.

use crate::PiNasCore;
use crate::manager::map_store_err;
use pinas_protocol::{
    BlockDevice, DeviceId, ErrorInfo, ErrorKind, FormatDiskRequest, FormatFilesystem, MountRequest,
    PartitionInfo, SambaShare, SmartHealth, StorageOverview,
};
use pinas_ssh::shell_quote;
use serde::Deserialize;
use serde_json::Value;

const SYSTEM_MOUNTS: &[&str] = &["/", "/boot", "/boot/firmware", "[SWAP]"];

#[derive(Deserialize)]
struct RawLsblk {
    #[serde(default)]
    blockdevices: Vec<RawBlock>,
}

#[derive(Deserialize)]
struct RawBlock {
    name: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    fstype: Option<String>,
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    mountpoint: Option<String>,
    #[serde(default)]
    tran: Option<String>,
    #[serde(default)]
    rm: Option<bool>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    children: Vec<RawBlock>,
}

fn clean_opt(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Parse `lsblk -J -b -o NAME,PATH,SIZE,TYPE,FSTYPE,UUID,LABEL,MOUNTPOINT,TRAN,RM,MODEL,SERIAL`.
///
/// Filters out `loop` and `zram` devices, and marks any disk containing `/`, `/boot`,
/// `/boot/firmware`, `[SWAP]`, or named `mmcblk0` as `is_system_disk = true`.
pub fn parse_lsblk_json(raw: &str) -> Result<Vec<BlockDevice>, serde_json::Error> {
    let parsed: RawLsblk = serde_json::from_str(raw.trim())?;
    let mut disks = Vec::new();
    for b in parsed.blockdevices {
        if b.kind != "disk" || b.name.starts_with("loop") || b.name.starts_with("zram") {
            continue;
        }
        let mut partitions = Vec::new();
        let mut has_sys_mount = b.mountpoint.as_deref().is_some_and(|m| SYSTEM_MOUNTS.contains(&m));
        for ch in b.children {
            let mp = clean_opt(ch.mountpoint);
            let is_sys = mp.as_deref().is_some_and(|m| SYSTEM_MOUNTS.contains(&m));
            if is_sys {
                has_sys_mount = true;
            }
            partitions.push(PartitionInfo {
                path: clean_opt(ch.path).unwrap_or_else(|| format!("/dev/{}", ch.name)),
                name: ch.name,
                size_bytes: ch.size.unwrap_or(0),
                fstype: clean_opt(ch.fstype),
                uuid: clean_opt(ch.uuid),
                label: clean_opt(ch.label),
                mountpoint: mp,
                is_system: is_sys,
            });
        }
        let is_system_disk = has_sys_mount || b.name == "mmcblk0";
        let tran = clean_opt(b.tran);
        let smart_capable = matches!(tran.as_deref(), Some("usb" | "sata" | "nvme" | "ata"));
        disks.push(BlockDevice {
            path: clean_opt(b.path).unwrap_or_else(|| format!("/dev/{}", b.name)),
            name: b.name,
            model: clean_opt(b.model),
            serial: clean_opt(b.serial),
            transport: tran,
            size_bytes: b.size.unwrap_or(0),
            removable: b.rm.unwrap_or(false),
            is_system_disk,
            smart_capable,
            partitions,
        });
    }
    Ok(disks)
}

/// Parse PiNAS-managed Samba share stanzas concatenated from `/etc/samba/pinas.d/*.conf`.
pub fn parse_samba_shares(conf: &str) -> Vec<SambaShare> {
    let mut shares = Vec::new();
    let mut cur: Option<SambaShare> = None;

    for line in conf.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            if let Some(s) = cur.take() {
                shares.push(s);
            }
            cur = Some(SambaShare {
                name: name.trim().to_owned(),
                path: String::new(),
                comment: String::new(),
                read_only: false,
                guest_ok: false,
                time_machine: false,
                valid_users: None,
            });
            continue;
        }
        if let Some((k, v)) = t.split_once('=')
            && let Some(ref mut s) = cur
        {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "path" => s.path = val.to_owned(),
                "comment" => s.comment = val.to_owned(),
                "read only" => {
                    s.read_only = val.eq_ignore_ascii_case("yes") || val.eq_ignore_ascii_case("true")
                }
                "guest ok" => {
                    s.guest_ok = val.eq_ignore_ascii_case("yes") || val.eq_ignore_ascii_case("true")
                }
                "valid users" => s.valid_users = Some(val.to_owned()),
                "fruit:time machine" => {
                    s.time_machine = val.eq_ignore_ascii_case("yes") || val.eq_ignore_ascii_case("true");
                }
                _ => {}
            }
        }
    }
    if let Some(s) = cur {
        shares.push(s);
    }
    shares
}

/// Parse `smartctl -j -H -A` JSON output.
pub fn parse_smartctl_json(device_path: &str, raw: &str) -> SmartHealth {
    let Ok(v) = serde_json::from_str::<Value>(raw.trim()) else {
        return SmartHealth {
            device_path: device_path.to_owned(),
            available: false,
            passed: None,
            temperature_c: None,
            power_on_hours: None,
            summary: "SMART data unavailable.".into(),
            warning: Some(
                "Install `smartmontools` or verify your USB-to-SATA bridge supports SMART passthrough."
                    .into(),
            ),
        };
    };
    let passed = v.pointer("/smart_status/passed").and_then(Value::as_bool);
    let temp = v.pointer("/temperature/current").and_then(Value::as_i64).and_then(|t| i32::try_from(t).ok());
    let poh = v.pointer("/power_on_time/hours").and_then(Value::as_u64);
    let available = passed.is_some() || temp.is_some() || poh.is_some();
    let summary = match passed {
        Some(true) => "SMART health check PASSED.".into(),
        Some(false) => "SMART health check FAILED — back up this drive immediately!".into(),
        None if available => "Drive responded without an overall pass/fail flag.".into(),
        None => "Drive did not report SMART attributes.".into(),
    };
    let warning = if !available {
        Some("Many inexpensive USB enclosures block SMART passthrough.".into())
    } else {
        None
    };
    SmartHealth {
        device_path: device_path.to_owned(),
        available,
        passed,
        temperature_c: temp,
        power_on_hours: poh,
        summary,
        warning,
    }
}

/// Validate a whole-disk block path (`/dev/sd[a-z]` or `/dev/nvme[0-9]+n[0-9]+`).
/// Explicitly rejects `mmcblk0` and partitions so the system SD card can never be targeted.
pub fn validate_block_path(path: &str) -> Result<(), ErrorInfo> {
    let Some(name) = path.strip_prefix("/dev/") else {
        return Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid disk path `{path}`."), None));
    };
    let is_sd = name.len() == 3 && name.starts_with("sd") && name.as_bytes()[2].is_ascii_lowercase();
    let is_nvme = name.strip_prefix("nvme").is_some_and(|rest| {
        rest.split_once('n').is_some_and(|(a, b)| {
            !a.is_empty()
                && !b.is_empty()
                && a.chars().all(|c| c.is_ascii_digit())
                && b.chars().all(|c| c.is_ascii_digit())
        })
    });
    if is_sd || is_nvme {
        Ok(())
    } else {
        Err(ErrorInfo::new(
            ErrorKind::InvalidInput,
            format!("Refusing non-data disk path `{path}`."),
            Some("Only external whole disks such as /dev/sda or /dev/nvme0n1 are allowed."),
        ))
    }
}

/// Validate a mount point under `/mnt/`, `/srv/`, or `/media/`.
pub fn validate_mountpoint(mp: &str) -> Result<(), ErrorInfo> {
    let allowed = mp.starts_with("/mnt/") || mp.starts_with("/srv/") || mp.starts_with("/media/");
    let safe = !mp.contains("..")
        && mp.len() <= 128
        && mp.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c));
    if allowed && safe {
        Ok(())
    } else {
        Err(ErrorInfo::new(
            ErrorKind::InvalidInput,
            format!("Invalid mount point `{mp}`."),
            Some("Choose a directory under /mnt/, /srv/, or /media/ with no spaces or `..`."),
        ))
    }
}

/// Validate a filesystem UUID.
pub fn validate_uuid(uuid: &str) -> Result<(), ErrorInfo> {
    let ok = !uuid.is_empty() && uuid.len() <= 64 && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid UUID `{uuid}`."), None))
    }
}

/// Validate a Samba share name.
pub fn validate_share_name(name: &str) -> Result<(), ErrorInfo> {
    let ok = !name.is_empty()
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid share name `{name}`."), None))
    }
}

/// Validate a short filesystem volume label.
pub fn validate_fs_label(label: &str) -> Result<(), ErrorInfo> {
    let ok = label.len() <= 16 && label.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(
            ErrorKind::InvalidInput,
            "Label must be at most 16 letters, digits, hyphens, or underscores.",
            None,
        ))
    }
}

impl PiNasCore {
    /// Discover block devices, managed Samba shares, service states, and NFS exports.
    pub async fn storage_overview(&self, id: &DeviceId) -> Result<StorageOverview, ErrorInfo> {
        let dev = self
            .store
            .get_device(id)
            .map_err(map_store_err)?
            .ok_or_else(|| ErrorInfo::new(ErrorKind::InvalidInput, "Device not found.", None))?;

        let script = r#"
echo "===LSBLK==="
lsblk -J -b -o NAME,PATH,SIZE,TYPE,FSTYPE,UUID,LABEL,MOUNTPOINT,TRAN,RM,MODEL,SERIAL
echo "===SAMBA_STATUS==="
(command -v smbd >/dev/null 2>&1 || [ -x /usr/sbin/smbd ]) && echo "INSTALLED=1" || echo "INSTALLED=0"
systemctl is-active --quiet smbd 2>/dev/null && echo "ACTIVE=1" || echo "ACTIVE=0"
systemctl is-active --quiet wsdd2 2>/dev/null && echo "WSDD=1" || echo "WSDD=0"
echo "===SAMBA_SHARES==="
cat /etc/samba/pinas.d/*.conf 2>/dev/null || true
echo "===NFS==="
cat /etc/exports.d/pinas-*.exports 2>/dev/null || true
"#;
        let out = self.exec(id, script).await?;
        let mut section = "";
        let mut lsblk_buf = String::new();
        let mut samba_buf = String::new();
        let mut nfs_exports = Vec::new();
        let mut samba_installed = false;
        let mut samba_active = false;
        let mut wsdd_active = false;

        for line in out.stdout.lines() {
            match line.trim() {
                "===LSBLK===" => section = "lsblk",
                "===SAMBA_STATUS===" => section = "sstat",
                "===SAMBA_SHARES===" => section = "sconf",
                "===NFS===" => section = "nfs",
                _ => match section {
                    "lsblk" => {
                        lsblk_buf.push_str(line);
                        lsblk_buf.push('\n');
                    }
                    "sstat" => {
                        if line.trim() == "INSTALLED=1" {
                            samba_installed = true;
                        } else if line.trim() == "ACTIVE=1" {
                            samba_active = true;
                        } else if line.trim() == "WSDD=1" {
                            wsdd_active = true;
                        }
                    }
                    "sconf" => {
                        samba_buf.push_str(line);
                        samba_buf.push('\n');
                    }
                    "nfs" if !line.trim().is_empty() && !line.trim().starts_with('#') => {
                        nfs_exports.push(line.trim().to_owned());
                    }
                    _ => {}
                },
            }
        }

        let disks = parse_lsblk_json(&lsblk_buf).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Could not parse lsblk JSON: {e}"), None)
        })?;
        let shares = parse_samba_shares(&samba_buf);
        let smb_host_hint = dev.hostname;
        Ok(StorageOverview {
            disks,
            shares,
            samba_installed,
            samba_active,
            wsdd_active,
            nfs_exports,
            smb_host_hint,
        })
    }

    /// Safely partition and format an external drive after live identity & typed confirmation checks.
    pub async fn format_disk(&self, id: &DeviceId, req: FormatDiskRequest) -> Result<(), ErrorInfo> {
        validate_block_path(&req.device_path)?;
        validate_fs_label(&req.label)?;
        let ov = self.storage_overview(id).await?;
        let disk = ov.disks.iter().find(|d| d.path == req.device_path).ok_or_else(|| {
            ErrorInfo::new(ErrorKind::InvalidInput, format!("Disk `{}` not found.", req.device_path), None)
        })?;
        if disk.is_system_disk {
            return Err(ErrorInfo::new(
                ErrorKind::Unsupported,
                "Refusing to format the system disk.",
                Some("PiNAS never formats disks containing /, /boot, /boot/firmware, or swap."),
            ));
        }
        if req.confirm_device_name.trim() != disk.name {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                format!("Confirmation text must exactly match `{}`.", disk.name),
                None,
            ));
        }
        if disk.size_bytes != req.expected_size_bytes {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Disk capacity changed since preview; refresh Storage before formatting.",
                None,
            ));
        }
        if let Some(ref exp_serial) = req.expected_serial
            && disk.serial.as_deref() != Some(exp_serial.as_str())
        {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Disk serial number mismatch; refusing to format.",
                None,
            ));
        }

        let dev_q = shell_quote(&disk.path);
        let lbl = if req.label.trim().is_empty() { "PiNAS" } else { req.label.trim() };
        let lbl_q = shell_quote(lbl);
        let part_expr =
            if disk.path.contains("nvme") { format!("{}p1", disk.path) } else { format!("{}1", disk.path) };
        let part_q = shell_quote(&part_expr);
        let mkfs_cmd = match req.filesystem {
            FormatFilesystem::Ext4 => format!("mkfs.ext4 -F -L {lbl_q} {part_q}"),
            FormatFilesystem::Exfat => {
                format!(
                    "(command -v mkfs.exfat >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y exfatprogs >/dev/null) && mkfs.exfat -L {lbl_q} {part_q}"
                )
            }
        };
        let script = format!(
            "#!/bin/bash\nset -euo pipefail\n\
             for p in $(lsblk -nr -o MOUNTPOINT {dev_q}); do [ -n \"$p\" ] && umount \"$p\" || true; done\n\
             command -v parted >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y parted >/dev/null\n\
             parted -s {dev_q} mklabel gpt mkpart primary 0% 100%\n\
             partprobe {dev_q} || true\n\
             sleep 2\n\
             {mkfs_cmd}\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "format_disk", &disk.path, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Format failed (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        Ok(())
    }

    /// Mount a partition by UUID (optionally adding a `nofail` entry to `/etc/fstab`).
    pub async fn mount_partition(&self, id: &DeviceId, req: MountRequest) -> Result<(), ErrorInfo> {
        validate_uuid(&req.uuid)?;
        validate_mountpoint(&req.mountpoint)?;
        let fstype = if req.fstype.trim().is_empty() { "auto" } else { req.fstype.trim() };
        if !fstype.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid fstype `{fstype}`."), None));
        }
        let mp_q = shell_quote(&req.mountpoint);
        let uuid_q = shell_quote(&req.uuid);
        let fs_q = shell_quote(fstype);
        let fstab_block = if req.persistent_fstab {
            format!(
                "sed -i '/^UUID={}/d' /etc/fstab\n\
                 printf 'UUID=%s %s %s defaults,nofail,x-systemd.device-timeout=10 0 2\\n' {uuid_q} {mp_q} {fs_q} >> /etc/fstab\n\
                 systemctl daemon-reload\n",
                req.uuid
            )
        } else {
            String::new()
        };
        let chown_block = match req.owner.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(user) => {
                format!("id {u} >/dev/null 2>&1 && chown {u}:{u} {mp_q} || true\n", u = shell_quote(user))
            }
            None => String::new(),
        };
        let script = format!(
            "#!/bin/bash\nset -euo pipefail\n\
             mkdir -p {mp_q}\n\
             {fstab_block}\
             mount -U {uuid_q} {mp_q}\n\
             {chown_block}"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "mount_partition", &req.mountpoint, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Mount failed (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        Ok(())
    }

    /// Unmount a non-system mount point (optionally removing its `/etc/fstab` line).
    pub async fn unmount_partition(
        &self,
        id: &DeviceId,
        mountpoint: &str,
        remove_fstab: bool,
    ) -> Result<(), ErrorInfo> {
        validate_mountpoint(mountpoint)?;
        let mp_q = shell_quote(mountpoint);
        let fstab_line = if remove_fstab {
            format!(
                "awk -v mp={mp_q} '$2 != mp' /etc/fstab > /etc/fstab.pinas.tmp && mv /etc/fstab.pinas.tmp /etc/fstab && systemctl daemon-reload\n"
            )
        } else {
            String::new()
        };
        let script = format!("#!/bin/bash\nset -euo pipefail\numount {mp_q}\n{fstab_line}");
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "unmount_partition", mountpoint, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Unmount failed (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        Ok(())
    }

    /// Inspect SMART health for an external drive via `smartctl -j -H -A`.
    pub async fn smart_health(&self, id: &DeviceId, device_path: &str) -> Result<SmartHealth, ErrorInfo> {
        validate_block_path(device_path)?;
        let dev_q = shell_quote(device_path);
        let script = format!(
            "#!/bin/bash\ncommand -v smartctl >/dev/null 2>&1 || exit 127\nsmartctl -j -H -A {dev_q} 2>/dev/null || true\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        if out.exit_code == 127 {
            return Ok(SmartHealth {
                device_path: device_path.to_owned(),
                available: false,
                passed: None,
                temperature_c: None,
                power_on_hours: None,
                summary: "smartmontools is not installed on this Pi.".into(),
                warning: Some("Install `smartmontools` from the Packages tab to enable SMART checks.".into()),
            });
        }
        Ok(parse_smartctl_json(device_path, &out.stdout))
    }

    /// Remove a PiNAS-managed Samba share and reload `smbd`.
    pub async fn samba_remove_share(&self, id: &DeviceId, share_name: &str) -> Result<(), ErrorInfo> {
        validate_share_name(share_name)?;
        let name_q = shell_quote(&format!("/etc/samba/pinas.d/{share_name}.conf"));
        let script = format!(
            "#!/bin/bash\nset -euo pipefail\n\
             rm -f {name_q}\n\
             if ls /etc/samba/pinas.d/*.conf >/dev/null 2>&1; then\n\
               cat /etc/samba/pinas.d/*.conf > /etc/samba/pinas-shares.conf\n\
             else\n\
               : > /etc/samba/pinas-shares.conf\n\
             fi\n\
             systemctl reload smbd >/dev/null 2>&1 || true\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "samba_remove_share", share_name, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Could not remove share `{share_name}`: {}", out.stderr.trim()),
                None,
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_pi_zero_2_w_lsblk_json() {
        let sample = r#"{
            "blockdevices": [
                {"name":"loop0","path":"/dev/loop0","size":435159040,"type":"loop","fstype":"swap","mountpoint":null,"rm":false},
                {"name":"mmcblk0","path":"/dev/mmcblk0","size":63864569856,"type":"disk","tran":"mmc","rm":false,
                 "children":[
                    {"name":"mmcblk0p1","path":"/dev/mmcblk0p1","size":536870912,"type":"part","fstype":"vfat","uuid":"AAAA-1111","mountpoint":"/boot/firmware"},
                    {"name":"mmcblk0p2","path":"/dev/mmcblk0p2","size":63327698944,"type":"part","fstype":"ext4","uuid":"bbbb-2222","mountpoint":"/"}
                 ]},
                {"name":"sda","path":"/dev/sda","size":1000204886016,"type":"disk","tran":"usb","rm":false,"model":"Elements 2621","serial":"WX123",
                 "children":[
                    {"name":"sda1","path":"/dev/sda1","size":1000203091968,"type":"part","fstype":"ext4","uuid":"1234-abcd","label":"Media","mountpoint":"/mnt/media"}
                 ]},
                {"name":"zram0","path":"/dev/zram0","size":435159040,"type":"disk","fstype":"swap","mountpoint":"[SWAP]"}
            ]
        }"#;
        let disks = parse_lsblk_json(sample).unwrap();
        assert_eq!(disks.len(), 2);
        assert!(disks[0].is_system_disk);
        assert!(disks[0].partitions[1].is_system);
        assert!(!disks[1].is_system_disk);
        assert!(disks[1].smart_capable);
        assert_eq!(disks[1].serial.as_deref(), Some("WX123"));
        assert_eq!(disks[1].partitions[0].label.as_deref(), Some("Media"));
    }

    #[test]
    fn parses_samba_and_smartctl() {
        let conf = "[media]\n   path = /mnt/media\n   read only = no\n   guest ok = yes\n   fruit:time machine = yes\n";
        let shares = parse_samba_shares(conf);
        assert_eq!(shares.len(), 1);
        assert_eq!(shares[0].name, "media");
        assert!(shares[0].guest_ok);
        assert!(shares[0].time_machine);

        let smart =
            r#"{"smart_status":{"passed":true},"temperature":{"current":34},"power_on_time":{"hours":120}}"#;
        let sh = parse_smartctl_json("/dev/sda", smart);
        assert!(sh.available);
        assert_eq!(sh.passed, Some(true));
        assert_eq!(sh.temperature_c, Some(34));
        assert_eq!(sh.power_on_hours, Some(120));
    }

    #[test]
    fn hostile_storage_inputs_never_panic() {
        for garbage in ["", "   ", "{", "null", "{}", "{\"blockdevices\":null}", "\x00\x01"] {
            let _ = parse_lsblk_json(garbage);
            let _ = parse_samba_shares(garbage);
            let _ = parse_smartctl_json("/dev/sda", garbage);
        }
        assert!(validate_block_path("/dev/mmcblk0").is_err());
        assert!(validate_block_path("/dev/sda;rm").is_err());
        assert!(validate_block_path("/etc/passwd").is_err());
        assert!(validate_mountpoint("/").is_err());
        assert!(validate_mountpoint("/mnt/../etc").is_err());
        assert!(validate_uuid("bad'uuid").is_err());
        assert!(validate_share_name("../root").is_err());
    }

    #[test]
    fn validators_refuse_system_disk_and_bad_paths() {
        assert!(validate_block_path("/dev/sda").is_ok());
        assert!(validate_block_path("/dev/nvme0n1").is_ok());
        assert!(validate_block_path("/dev/mmcblk0").is_err());
        assert!(validate_block_path("/dev/sda1").is_err());
        assert!(validate_mountpoint("/mnt/nas").is_ok());
        assert!(validate_mountpoint("/etc").is_err());
        assert!(validate_mountpoint("/mnt/../root").is_err());
        assert!(validate_uuid("1234-abcd").is_ok());
        assert!(validate_uuid("bad;id").is_err());
    }
}
