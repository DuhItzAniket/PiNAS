//! Phase 2 Control helpers: telemetry, systemd services, apt packages, journald logs,
//! `config.txt` boot toggles & backups, and strict input validators.

use pinas_protocol::{
    BootToggle, DiskUsage, ErrorInfo, ErrorKind, LogQuery, PackageSummary, RecommendedApp, ServiceInfo,
    TelemetrySnapshot, ThrottleFlags,
};
use pinas_ssh::shell_quote;
use serde::Deserialize;
use std::collections::HashMap;

/// Maximum bytes read when previewing/editing a remote text file in the GUI.
pub const MAX_TEXT_PREVIEW_BYTES: usize = 512 * 1024;

/// Maximum bytes allowed when uploading/downloading a file via SFTP in the GUI.
pub const MAX_FILE_TRANSFER_BYTES: usize = 64 * 1024 * 1024;

/// Single POSIX `sh` script emitting one JSON line of live Raspberry Pi telemetry.
pub const TELEMETRY_SCRIPT: &str = r#"
esc() { printf '%s' "$1" | tr -d '\0\r\n' | sed 's/\\/\\\\/g; s/"/\\"/g'; }
s1=$(awk '/^cpu /{print $2,$3,$4,$5,$6,$7,$8; exit}' /proc/stat)
sleep 0.2
s2=$(awk '/^cpu /{print $2,$3,$4,$5,$6,$7,$8; exit}' /proc/stat)
cpu_pct=$(awk -v a="$s1" -v b="$s2" 'BEGIN{
  split(a,x," "); split(b,y," ");
  t1=0; t2=0; for(i=1;i<=7;i++){t1+=x[i]; t2+=y[i];}
  d=t2-t1; id=(y[4]+y[5])-(x[4]+x[5]);
  if(d<=0) print "0.0"; else printf "%.1f", (1.0 - id/d)*100.0;
}')
read -r l1 l5 l15 _ < /proc/loadavg
temp_c=""
if [ -r /sys/class/thermal/thermal_zone0/temp ]; then
  t_raw=$(cat /sys/class/thermal/thermal_zone0/temp 2>/dev/null)
  [ -n "$t_raw" ] && temp_c=$(awk -v v="$t_raw" 'BEGIN{printf "%.1f", v/1000.0}')
fi
thr=""
if command -v vcgencmd >/dev/null 2>&1; then
  thr=$(vcgencmd get_throttled 2>/dev/null | sed 's/^throttled=//')
fi
mem_tot=$(awk '/^MemTotal:/{print $2; exit}' /proc/meminfo)
mem_av=$(awk '/^MemAvailable:/{print $2; exit}' /proc/meminfo)
sw_tot=$(awk '/^SwapTotal:/{print $2; exit}' /proc/meminfo)
sw_fr=$(awk '/^SwapFree:/{print $2; exit}' /proc/meminfo)
ram_tot=$(( ${mem_tot:-0} / 1024 ))
ram_used=$(( (${mem_tot:-0} - ${mem_av:-0}) / 1024 ))
[ "$ram_used" -lt 0 ] && ram_used=0
sw_total_mb=$(( ${sw_tot:-0} / 1024 ))
sw_used_mb=$(( (${sw_tot:-0} - ${sw_fr:-0}) / 1024 ))
[ "$sw_used_mb" -lt 0 ] && sw_used_mb=0
up_s=$(awk '{printf "%d", $1}' /proc/uptime)
rx=$(awk 'NR>2 && $1 !~ /^lo:/{s+=$2} END{printf "%.0f", s+0}' /proc/net/dev)
tx=$(awk 'NR>2 && $1 !~ /^lo:/{s+=$10} END{printf "%.0f", s+0}' /proc/net/dev)
disks=$(df -Pk -x tmpfs -x devtmpfs -x squashfs -x overlay 2>/dev/null | awk 'NR>1 && $1 ~ /^\//{
  gsub(/\\/,"\\\\",$1); gsub(/"/,"\\\"",$1);
  gsub(/\\/,"\\\\",$6); gsub(/"/,"\\\"",$6);
  pct=$5; gsub(/%/,"",pct);
  if(out!="") out=out",";
  out=out sprintf("{\"fs\":\"%s\",\"mount\":\"%s\",\"total_kb\":%s,\"used_kb\":%s,\"pct\":%d}",$1,$6,$2,$3,pct+0);
} END{print out}')
printf '{"cpu_pct":%s,"load_1m":%s,"load_5m":%s,"load_15m":%s,"temp_c":"%s","throttled":"%s","ram_used_mb":%s,"ram_total_mb":%s,"swap_used_mb":%s,"swap_total_mb":%s,"uptime_secs":%s,"net_rx_bytes":%s,"net_tx_bytes":%s,"disks":[%s]}\n' \
  "${cpu_pct:-0}" "${l1:-0}" "${l5:-0}" "${l15:-0}" "$(esc "$temp_c")" "$(esc "$thr")" \
  "$ram_used" "$ram_tot" "$sw_used_mb" "$sw_total_mb" "${up_s:-0}" "${rx:-0}" "${tx:-0}" "$disks"
"#;

#[derive(Deserialize)]
struct RawDisk {
    fs: String,
    mount: String,
    total_kb: u64,
    used_kb: u64,
    pct: u8,
}

#[derive(Deserialize)]
struct RawTelemetry {
    cpu_pct: f32,
    load_1m: f32,
    load_5m: f32,
    load_15m: f32,
    temp_c: String,
    throttled: String,
    ram_used_mb: u64,
    ram_total_mb: u64,
    swap_used_mb: u64,
    swap_total_mb: u64,
    uptime_secs: u64,
    net_rx_bytes: u64,
    net_tx_bytes: u64,
    #[serde(default)]
    disks: Vec<RawDisk>,
}

/// Parse a hex string like `"0x50005"` into a `u32`.
pub fn parse_throttled_hex(raw: &str) -> Option<u32> {
    let s = raw.trim().strip_prefix("throttled=").unwrap_or(raw.trim());
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if hex.is_empty() {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Decode Raspberry Pi firmware throttling bits into plain-language warnings.
pub fn decode_throttled(raw: u32) -> ThrottleFlags {
    let mut f = ThrottleFlags {
        under_voltage_now: raw & 0x1 != 0,
        arm_freq_capped_now: raw & 0x2 != 0,
        throttled_now: raw & 0x4 != 0,
        soft_temp_limit_now: raw & 0x8 != 0,
        under_voltage_occurred: raw & 0x10000 != 0,
        arm_freq_capped_occurred: raw & 0x20000 != 0,
        throttled_occurred: raw & 0x40000 != 0,
        soft_temp_limit_occurred: raw & 0x80000 != 0,
        warnings: Vec::new(),
    };
    if f.under_voltage_now {
        f.warnings.push("Under-voltage right now — your power supply or USB cable is too weak.".into());
    } else if f.under_voltage_occurred {
        f.warnings.push("Under-voltage occurred since boot — consider a stronger 5 V power supply.".into());
    }
    if f.throttled_now {
        f.warnings.push("CPU is currently throttled — check cooling and power supply.".into());
    } else if f.throttled_occurred {
        f.warnings.push("CPU was throttled since boot — check heatsink/airflow or power.".into());
    }
    if f.soft_temp_limit_now || f.soft_temp_limit_occurred {
        f.warnings
            .push("Temperature reached the soft limit — improving airflow will help performance.".into());
    }
    if f.arm_freq_capped_now {
        f.warnings.push("ARM clock speed is currently capped.".into());
    }
    f
}

/// Parse the JSON emitted by [`TELEMETRY_SCRIPT`].
pub fn parse_telemetry_json(raw: &str, sampled_at: String) -> Result<TelemetrySnapshot, serde_json::Error> {
    let line = raw
        .lines()
        .map(str::trim)
        .rfind(|l| l.starts_with('{') && l.ends_with('}'))
        .unwrap_or_else(|| raw.trim());
    let p: RawTelemetry = serde_json::from_str(line)?;
    let throttled_raw = parse_throttled_hex(&p.throttled);
    let throttle_flags = throttled_raw.map(decode_throttled).unwrap_or_default();
    let to_gb = |kb: u64| ((kb as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0;
    let disks = p
        .disks
        .into_iter()
        .map(|d| DiskUsage {
            mount: d.mount,
            filesystem: d.fs,
            used_gb: to_gb(d.used_kb),
            total_gb: to_gb(d.total_kb),
            used_pct: d.pct.min(100),
        })
        .collect();
    Ok(TelemetrySnapshot {
        cpu_pct: p.cpu_pct.clamp(0.0, 100.0),
        load_1m: p.load_1m,
        load_5m: p.load_5m,
        load_15m: p.load_15m,
        temp_c: p.temp_c.trim().parse::<f32>().ok(),
        throttled_raw,
        throttle_flags,
        ram_used_mb: p.ram_used_mb,
        ram_total_mb: p.ram_total_mb,
        swap_used_mb: p.swap_used_mb,
        swap_total_mb: p.swap_total_mb,
        uptime_secs: p.uptime_secs,
        disks,
        net_rx_bytes: p.net_rx_bytes,
        net_tx_bytes: p.net_tx_bytes,
        sampled_at,
    })
}

/// Parse `systemctl list-units --type=service --all --no-pager --no-legend --plain`.
pub fn parse_services_output(output: &str) -> Vec<ServiceInfo> {
    let mut services = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(unit) = parts.next() else { continue };
        let Some(load_state) = parts.next() else { continue };
        let Some(active_state) = parts.next() else { continue };
        let Some(sub_state) = parts.next() else { continue };
        let description = parts.collect::<Vec<_>>().join(" ");
        services.push(ServiceInfo {
            unit: unit.to_owned(),
            load_state: load_state.to_owned(),
            active_state: active_state.to_owned(),
            sub_state: sub_state.to_owned(),
            description,
        });
    }
    services
}

/// Curated recommended Debian packages shown in the Packages tab.
pub fn recommended_apps() -> Vec<RecommendedApp> {
    vec![
        RecommendedApp {
            id: "htop".into(),
            package: "htop".into(),
            name: "htop".into(),
            summary: "Interactive process & memory viewer.".into(),
            category: "Monitoring".into(),
        },
        RecommendedApp {
            id: "btop".into(),
            package: "btop".into(),
            name: "btop".into(),
            summary: "Modern system monitor with graphs.".into(),
            category: "Monitoring".into(),
        },
        RecommendedApp {
            id: "tmux".into(),
            package: "tmux".into(),
            name: "tmux".into(),
            summary: "Keep terminal sessions alive after disconnecting.".into(),
            category: "Utilities".into(),
        },
        RecommendedApp {
            id: "git".into(),
            package: "git".into(),
            name: "Git".into(),
            summary: "Version control for scripts & projects.".into(),
            category: "Utilities".into(),
        },
        RecommendedApp {
            id: "curl".into(),
            package: "curl".into(),
            name: "curl".into(),
            summary: "HTTP command-line tool.".into(),
            category: "Utilities".into(),
        },
        RecommendedApp {
            id: "rsync".into(),
            package: "rsync".into(),
            name: "rsync".into(),
            summary: "Fast incremental file sync & backups.".into(),
            category: "NAS".into(),
        },
        RecommendedApp {
            id: "samba".into(),
            package: "samba".into(),
            name: "Samba".into(),
            summary: "Windows/macOS SMB network file sharing.".into(),
            category: "NAS".into(),
        },
        RecommendedApp {
            id: "smartmontools".into(),
            package: "smartmontools".into(),
            name: "SMART Tools".into(),
            summary: "Hard-drive & SSD health monitoring.".into(),
            category: "NAS".into(),
        },
        RecommendedApp {
            id: "iw".into(),
            package: "iw".into(),
            name: "iw".into(),
            summary: "Wi-Fi interface & hotspot diagnostics.".into(),
            category: "Network".into(),
        },
        RecommendedApp {
            id: "fail2ban".into(),
            package: "fail2ban".into(),
            name: "Fail2Ban".into(),
            summary: "Automatically block brute-force SSH attempts.".into(),
            category: "Security".into(),
        },
    ]
}

/// Parse `apt-cache search` output combined with installed `dpkg-query` output (`pkg\tver`).
pub fn parse_apt_search(search_out: &str, installed_out: &str, limit: usize) -> Vec<PackageSummary> {
    let mut installed: HashMap<&str, &str> = HashMap::new();
    for line in installed_out.lines() {
        if let Some((pkg, ver)) = line.split_once('\t') {
            installed.insert(pkg.trim(), ver.trim());
        }
    }
    let mut out = Vec::new();
    for line in search_out.lines() {
        let Some((name, summary)) = line.split_once(" - ") else {
            continue;
        };
        let name = name.trim();
        let ver = installed.get(name).map(|v| (*v).to_owned());
        out.push(PackageSummary {
            name: name.to_owned(),
            installed: ver.is_some(),
            version: ver,
            summary: summary.trim().to_owned(),
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Build a safely quoted `journalctl` command for `query`.
pub fn build_journalctl_command(query: &LogQuery) -> Result<String, ErrorInfo> {
    let lines = query.lines.clamp(10, 1000);
    let mut parts =
        vec!["journalctl".to_owned(), "--no-pager".to_owned(), "-n".to_owned(), lines.to_string()];
    if let Some(ref u) = query.unit {
        let u = u.trim();
        if !u.is_empty() {
            validate_unit_name(u)?;
            parts.push("-u".to_owned());
            parts.push(shell_quote(u));
        }
    }
    if let Some(ref p) = query.priority {
        let p = p.trim();
        if !p.is_empty() && p != "all" {
            if !["emerg", "alert", "crit", "err", "warning", "notice", "info", "debug"].contains(&p) {
                return Err(ErrorInfo::new(
                    ErrorKind::InvalidInput,
                    format!("Invalid log priority `{p}`."),
                    None,
                ));
            }
            parts.push("-p".to_owned());
            parts.push(p.to_owned());
        }
    }
    if let Some(ref s) = query.since {
        let s = s.trim();
        if s == "boot" {
            parts.push("-b".to_owned());
        } else if !s.is_empty() {
            parts.push("--since".to_owned());
            parts.push(shell_quote(s));
        }
    }
    Ok(parts.join(" "))
}

const BOOT_TOGGLE_SPECS: &[(&str, &str, &str, &str)] = &[
    ("i2c", "I2C Interface", "Enable I2C bus for sensors and small displays.", "dtparam=i2c_arm=on"),
    ("spi", "SPI Interface", "Enable SPI bus for displays, ADCs, and RF modules.", "dtparam=spi=on"),
    ("uart", "Serial UART", "Enable serial console/GPIO UART pins.", "enable_uart=1"),
    ("audio", "Onboard Audio", "Enable audio output driver.", "dtparam=audio=on"),
    ("camera", "Camera Auto-Detect", "Automatically load camera sensor overlays.", "camera_auto_detect=1"),
    ("arm_boost", "ARM Turbo Boost", "Allow higher default boost clocks on supported boards.", "arm_boost=1"),
    (
        "usb_gadget",
        "USB Cable Networking",
        "Load dwc2 in peripheral mode for USB Ethernet gadget.",
        "dtoverlay=dwc2,dr_mode=peripheral",
    ),
];

/// Parse known structured toggles out of a Raspberry Pi `config.txt`.
pub fn parse_boot_toggles(raw: &str) -> Vec<BootToggle> {
    let active: Vec<&str> =
        raw.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    BOOT_TOGGLE_SPECS
        .iter()
        .map(|(key, label, desc, directive)| BootToggle {
            key: (*key).to_owned(),
            label: (*label).to_owned(),
            description: (*desc).to_owned(),
            enabled: active.contains(directive),
        })
        .collect()
}

/// Apply structured toggle edits to `raw`, appending newly enabled directives under `[all]`.
pub fn apply_boot_toggles(raw: &str, toggles: &[BootToggle]) -> String {
    let mut lines: Vec<String> = raw.lines().map(str::to_owned).collect();
    let mut to_add = Vec::new();
    for t in toggles {
        let Some((_, _, _, directive)) = BOOT_TOGGLE_SPECS.iter().find(|(k, _, _, _)| *k == t.key) else {
            continue;
        };
        let prefix = directive.split('=').take(2).collect::<Vec<_>>().join("=");
        lines.retain(|l| {
            let trimmed = l.trim();
            if trimmed == *directive {
                return false;
            }
            if t.key == "usb_gadget" && trimmed.starts_with("dtoverlay=dwc2") {
                return false;
            }
            if (t.key == "i2c" || t.key == "spi" || t.key == "audio")
                && trimmed.starts_with(&prefix)
                && !trimmed.starts_with('#')
            {
                return false;
            }
            true
        });
        if t.enabled {
            to_add.push((*directive).to_owned());
        }
    }
    if !to_add.is_empty() {
        let last_section = lines.iter().map(|l| l.trim()).rfind(|l| l.starts_with('[') && l.ends_with(']'));
        if last_section != Some("[all]") {
            lines.push("[all]".to_owned());
        }
        lines.extend(to_add);
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Validate a systemd unit name (`ssh.service`, `user@1000.service`, etc.).
pub fn validate_unit_name(unit: &str) -> Result<(), ErrorInfo> {
    let ok = !unit.is_empty()
        && unit.len() <= 128
        && unit.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@:".contains(c));
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid service name `{unit}`."), None))
    }
}

/// Validate a Debian package name.
pub fn validate_package_name(pkg: &str) -> Result<(), ErrorInfo> {
    let ok = !pkg.is_empty()
        && pkg.len() <= 128
        && pkg.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && pkg.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+.-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid package name `{pkg}`."), None))
    }
}

/// Validate a Linux hostname (RFC 1123 label).
pub fn validate_hostname(host: &str) -> Result<(), ErrorInfo> {
    let ok = !host.is_empty()
        && host.len() <= 63
        && !host.starts_with('-')
        && !host.ends_with('-')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(
            ErrorKind::InvalidInput,
            format!("Invalid hostname `{host}`."),
            Some("Use letters, digits, and hyphens only (no spaces or leading/trailing hyphens)."),
        ))
    }
}

/// Validate an IANA timezone name (e.g. `Asia/Kolkata`, `UTC`).
pub fn validate_timezone(tz: &str) -> Result<(), ErrorInfo> {
    let ok = !tz.is_empty()
        && tz.len() <= 64
        && tz.chars().all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c));
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid timezone `{tz}`."), None))
    }
}

/// Validate a 2-letter ISO Wi-Fi country code (e.g. `IN`, `US`, `GB`).
pub fn validate_wifi_country(code: &str) -> Result<(), ErrorInfo> {
    let ok = code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic());
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(
            ErrorKind::InvalidInput,
            format!("Invalid Wi-Fi country code `{code}`."),
            Some("Use a 2-letter ISO code such as IN, US, GB, or DE."),
        ))
    }
}

/// Validate a `config.txt` backup filename (`config.txt.<digits>`).
pub fn validate_backup_name(name: &str) -> Result<(), ErrorInfo> {
    let ok = name.strip_prefix("config.txt.").is_some_and(|rest| {
        !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_')
    });
    if ok {
        Ok(())
    } else {
        Err(ErrorInfo::new(ErrorKind::InvalidInput, format!("Invalid backup filename `{name}`."), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_throttled_bits() {
        assert!(decode_throttled(0).warnings.is_empty());
        let uv = decode_throttled(0x50005);
        assert!(uv.under_voltage_now);
        assert!(uv.throttled_now);
        assert!(uv.under_voltage_occurred);
        assert!(uv.throttled_occurred);
        assert!(uv.warnings.iter().any(|w| w.contains("power supply")));
        assert_eq!(parse_throttled_hex("throttled=0x50000"), Some(0x50000));
    }

    #[test]
    fn parses_telemetry_sample() {
        let sample = r#"{"cpu_pct":18.5,"load_1m":0.24,"load_5m":0.18,"load_15m":0.10,"temp_c":"48.2","throttled":"0x0","ram_used_mb":142,"ram_total_mb":415,"swap_used_mb":0,"swap_total_mb":414,"uptime_secs":3621,"net_rx_bytes":102400,"net_tx_bytes":51200,"disks":[{"fs":"/dev/mmcblk0p2","mount":"/","total_kb":61865984,"used_kb":2411724,"pct":5}]}"#;
        let t = parse_telemetry_json(sample, "2026-12-24T00:00:00Z".into()).unwrap();
        assert!((t.cpu_pct - 18.5).abs() < 0.01);
        assert_eq!(t.temp_c, Some(48.2));
        assert_eq!(t.ram_total_mb, 415);
        assert_eq!(t.disks.len(), 1);
        assert_eq!(t.disks[0].mount, "/");
        assert!(t.throttle_flags.warnings.is_empty());
    }

    #[test]
    fn parses_services_and_apt_search() {
        let svc = "ssh.service loaded active running OpenBSD Secure Shell server\nfailed.service loaded failed failed Broken Demo\n";
        let list = parse_services_output(svc);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].unit, "ssh.service");
        assert_eq!(list[1].active_state, "failed");

        let pkgs = parse_apt_search(
            "htop - interactive processes viewer\nnginx - web server\n",
            "htop\t3.3.0-1\n",
            50,
        );
        assert_eq!(pkgs.len(), 2);
        assert!(pkgs[0].installed);
        assert_eq!(pkgs[0].version.as_deref(), Some("3.3.0-1"));
        assert!(!pkgs[1].installed);
    }

    #[test]
    fn boot_config_toggle_roundtrip() {
        let orig = "# comment\ndtparam=audio=on\n[all]\nenable_uart=1\n";
        let mut toggles = parse_boot_toggles(orig);
        assert!(toggles.iter().find(|t| t.key == "audio").unwrap().enabled);
        assert!(toggles.iter().find(|t| t.key == "uart").unwrap().enabled);
        assert!(!toggles.iter().find(|t| t.key == "i2c").unwrap().enabled);

        for t in &mut toggles {
            if t.key == "i2c" {
                t.enabled = true;
            }
            if t.key == "audio" {
                t.enabled = false;
            }
        }
        let updated = apply_boot_toggles(orig, &toggles);
        assert!(updated.contains("dtparam=i2c_arm=on"));
        assert!(!updated.contains("dtparam=audio=on"));
        assert!(updated.contains("enable_uart=1"));
    }

    #[test]
    fn validators_reject_injection() {
        assert!(validate_unit_name("NetworkManager.service").is_ok());
        assert!(validate_unit_name("ssh;rm -rf /").is_err());
        assert!(validate_package_name("htop").is_ok());
        assert!(validate_package_name("htop && id").is_err());
        assert!(validate_hostname("pi-nas-01").is_ok());
        assert!(validate_hostname("-bad").is_err());
        assert!(validate_wifi_country("IN").is_ok());
        assert!(validate_wifi_country("INDIA").is_err());
        assert!(validate_backup_name("config.txt.20261224_001500").is_ok());
        assert!(validate_backup_name("../etc/passwd").is_err());
    }

    #[test]
    fn hostile_inputs_never_panic() {
        for garbage in ["", "   ", "{", "null", "[]", "{\"cpu_pct\":\"nope\"}", "\x00\x01\x02"] {
            let _ = parse_telemetry_json(garbage, "2026-12-24T00:00:00Z".into());
            let _ = parse_services_output(garbage);
            let _ = parse_apt_search(garbage, garbage, 0);
            let _ = parse_boot_toggles(garbage);
            let _ = parse_throttled_hex(garbage);
        }
        assert!(validate_unit_name("").is_err());
        assert!(validate_unit_name("$(id)").is_err());
        assert!(validate_package_name("pkg|sh").is_err());
        assert!(validate_hostname("host`id`").is_err());
        assert!(validate_timezone("../../etc/shadow").is_err());
        assert!(validate_wifi_country("1A").is_err());
        assert!(validate_backup_name("config.txt.abc;id").is_err());
    }
}
