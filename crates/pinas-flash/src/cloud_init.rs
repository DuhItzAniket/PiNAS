//! Cloud-init NoCloud pre-configuration generator (`meta-data`, `user-data`,
//! `network-config`, and optional `config.txt` USB gadget overlay append).

use crate::{FlashError, cloud_init_meta_data};
use pinas_protocol::{CloudInitBundle, PreconfigOptions};
use std::path::Path;

/// Build a validated [`CloudInitBundle`] from user pre-configuration options.
pub fn build_cloud_init(opts: &PreconfigOptions) -> Result<CloudInitBundle, FlashError> {
    let hostname = opts.hostname.trim();
    if hostname.is_empty()
        || hostname.len() > 63
        || hostname.starts_with('-')
        || hostname.ends_with('-')
        || !hostname.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(FlashError::InvalidInput(format!("Invalid hostname `{hostname}`.")));
    }
    let username = opts.username.trim();
    if username.is_empty()
        || !username.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        || !username.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(FlashError::InvalidInput(format!("Invalid Linux username `{username}`.")));
    }
    if let Some(ref cc) = opts.wifi_country
        && !cc.trim().is_empty()
        && !(cc.trim().len() == 2 && cc.trim().chars().all(|c| c.is_ascii_alphabetic()))
    {
        return Err(FlashError::InvalidInput(format!("Invalid Wi-Fi country code `{cc}`.")));
    }

    let meta_data = cloud_init_meta_data(&format!("pinas-{hostname}"), hostname);

    let mut ud = String::from("#cloud-config\n");
    ud.push_str(&format!("hostname: {}\n", yaml_quote(hostname)));
    ud.push_str("manage_etc_hosts: true\n");
    ud.push_str("ssh_pwauth: true\n");
    if !opts.timezone.trim().is_empty() {
        ud.push_str(&format!("timezone: {}\n", yaml_quote(opts.timezone.trim())));
    }
    if !opts.locale.trim().is_empty() {
        ud.push_str(&format!("locale: {}\n", yaml_quote(opts.locale.trim())));
    }

    ud.push_str("users:\n");
    ud.push_str(&format!("  - name: {}\n", yaml_quote(username)));
    ud.push_str("    groups: [adm, dialout, cdrom, sudo, audio, video, plugdev, games, users, input, netdev, spi, i2c, gpio]\n");
    ud.push_str("    shell: /bin/bash\n");
    ud.push_str("    sudo: ALL=(ALL) NOPASSWD:ALL\n");
    ud.push_str("    lock_passwd: false\n");
    if let Some(ref key) = opts.ssh_public_key
        && !key.trim().is_empty()
    {
        ud.push_str("    ssh_authorized_keys:\n");
        ud.push_str(&format!("      - {}\n", yaml_quote(key.trim())));
    }

    if let Some(ref pw) = opts.password
        && !pw.is_empty()
    {
        ud.push_str("chpasswd:\n  expire: false\n  list: |\n");
        ud.push_str(&format!("    {username}:{pw}\n"));
    }

    let mut runcmd = vec!["systemctl enable --now ssh".to_owned()];
    if opts.enable_usb_gadget {
        runcmd.push("modprobe libcomposite || true".to_owned());
    }
    if let Some(ref cc) = opts.wifi_country
        && !cc.trim().is_empty()
    {
        let code = cc.trim().to_ascii_uppercase();
        runcmd.push(format!("raspi-config nonint do_wifi_country {code} || true"));
    }
    ud.push_str("runcmd:\n");
    for cmd in runcmd {
        ud.push_str(&format!("  - {}\n", yaml_quote(&cmd)));
    }

    let network_config = opts.wifi_ssid.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|ssid| {
        let mut nc = String::from("version: 2\nwifis:\n  wlan0:\n    dhcp4: true\n    optional: true\n");
        if let Some(ref cc) = opts.wifi_country
            && !cc.trim().is_empty()
        {
            nc.push_str(&format!("    regulatory-domain: {}\n", yaml_quote(&cc.trim().to_ascii_uppercase())));
        }
        nc.push_str("    access-points:\n");
        nc.push_str(&format!("      {}:\n", yaml_quote(ssid)));
        if let Some(ref pw) = opts.wifi_password
            && !pw.is_empty()
        {
            nc.push_str(&format!("        password: {}\n", yaml_quote(pw)));
        } else {
            nc.push_str("        {}\n");
        }
        nc
    });

    let mut config_txt_append = Vec::new();
    if opts.enable_usb_gadget {
        config_txt_append.push("dtoverlay=dwc2,dr_mode=peripheral".to_owned());
    }

    Ok(CloudInitBundle {
        meta_data,
        user_data: ud,
        network_config,
        config_txt_append,
        generated_public_key: opts.ssh_public_key.clone(),
    })
}

/// Write a [`CloudInitBundle`] into a mounted Raspberry Pi FAT boot partition directory.
pub fn apply_preconfig_to_boot_dir(
    boot_dir: &Path,
    bundle: &CloudInitBundle,
) -> Result<Vec<String>, FlashError> {
    if !boot_dir.is_dir() {
        return Err(FlashError::InvalidInput(format!(
            "Boot directory `{}` does not exist.",
            boot_dir.display()
        )));
    }
    let mut written = Vec::new();

    let meta_path = boot_dir.join("meta-data");
    std::fs::write(&meta_path, &bundle.meta_data).map_err(|e| FlashError::Io(e.to_string()))?;
    written.push("meta-data".to_owned());

    let user_path = boot_dir.join("user-data");
    std::fs::write(&user_path, &bundle.user_data).map_err(|e| FlashError::Io(e.to_string()))?;
    written.push("user-data".to_owned());

    if let Some(ref nc) = bundle.network_config {
        let nc_path = boot_dir.join("network-config");
        std::fs::write(&nc_path, nc).map_err(|e| FlashError::Io(e.to_string()))?;
        written.push("network-config".to_owned());
    }

    if !bundle.config_txt_append.is_empty() {
        let cfg_path = boot_dir.join("config.txt");
        let existing = std::fs::read_to_string(&cfg_path).unwrap_or_default();
        let mut next = existing.clone();
        let mut changed = false;
        for line in &bundle.config_txt_append {
            if !existing.lines().any(|l| l.trim() == line) {
                if !next.ends_with('\n') && !next.is_empty() {
                    next.push('\n');
                }
                next.push_str(line);
                next.push('\n');
                changed = true;
            }
        }
        if changed {
            std::fs::write(&cfg_path, next).map_err(|e| FlashError::Io(e.to_string()))?;
            written.push("config.txt".to_owned());
        }
    }

    Ok(written)
}

fn yaml_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_and_writes_cloud_init_bundle() {
        let opts = PreconfigOptions {
            hostname: "pinas-test".into(),
            username: "aniket".into(),
            password: Some("Secret@123".into()),
            ssh_public_key: Some("ssh-ed25519 AAAAC3 test".into()),
            wifi_ssid: Some("Aniket's Wifi".into()),
            wifi_password: Some("wifi-pass".into()),
            wifi_country: Some("in".into()),
            timezone: "Asia/Kolkata".into(),
            locale: "en_US.UTF-8".into(),
            enable_usb_gadget: true,
            enable_hotspot: false,
            hotspot_ssid: None,
            hotspot_password: None,
        };
        let bundle = build_cloud_init(&opts).unwrap();
        assert!(bundle.meta_data.contains("local-hostname: pinas-test"));
        assert!(bundle.user_data.contains("ssh-ed25519 AAAAC3 test"));
        assert!(bundle.network_config.as_deref().unwrap().contains("'Aniket''s Wifi'"));
        assert_eq!(bundle.config_txt_append, vec!["dtoverlay=dwc2,dr_mode=peripheral"]);

        let tmp = std::env::temp_dir().join(format!("pinas-ci-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("config.txt"), "[all]\nenable_uart=1\n").unwrap();
        let written = apply_preconfig_to_boot_dir(&tmp, &bundle).unwrap();
        assert!(written.contains(&"user-data".to_owned()));
        assert!(written.contains(&"network-config".to_owned()));
        assert!(written.contains(&"config.txt".to_owned()));
        let cfg = std::fs::read_to_string(tmp.join("config.txt")).unwrap();
        assert!(cfg.contains("dtoverlay=dwc2,dr_mode=peripheral"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
