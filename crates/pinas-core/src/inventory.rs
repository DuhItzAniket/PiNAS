//! Agentless hardware and OS inventory script + parser.

use pinas_boards::BoardDb;
use pinas_protocol::{Arch, DeviceInventory, NetInterface};
use serde::Deserialize;

/// POSIX `sh` script executed on the Pi to collect hardware and OS details as one JSON line.
pub const INVENTORY_SCRIPT: &str = r#"
esc() { printf '%s' "$1" | tr -d '\0\r\n' | sed 's/\\/\\\\/g; s/"/\\"/g'; }
model=""
[ -r /proc/device-tree/model ] && model=$(tr -d '\0' < /proc/device-tree/model)
hn=$(hostname 2>/dev/null || uname -n)
os_pretty=""; deb_ver=""
if [ -r /etc/os-release ]; then
  os_pretty=$(. /etc/os-release 2>/dev/null && printf '%s' "${PRETTY_NAME:-}")
  deb_ver=$(. /etc/os-release 2>/dev/null && printf '%s' "${VERSION_ID:-}")
fi
kernel=$(uname -r)
arch=$(uname -m)
ram_kb=$(awk '/^MemTotal:/{print $2; exit}' /proc/meminfo 2>/dev/null)
ram_mb=$(( ${ram_kb:-0} / 1024 ))
df_line=$(df -Pk / 2>/dev/null | awk 'NR==2{print $2" "$4}')
disk_tot=${df_line%% *}; disk_avail=${df_line##* }
[ -n "$disk_tot" ] || disk_tot=0
[ -n "$disk_avail" ] || disk_avail=0
ifaces=""
if command -v ip >/dev/null 2>&1; then
  for p in /sys/class/net/*; do
    n=${p##*/}
    [ "$n" = "lo" ] && continue
    st=$(cat "$p/operstate" 2>/dev/null || echo unknown)
    ip4=$(ip -4 -o addr show dev "$n" 2>/dev/null | awk '{print $4; exit}')
    [ -n "$ifaces" ] && ifaces="$ifaces,"
    ifaces="$ifaces{\"name\":\"$(esc "$n")\",\"ipv4\":\"$(esc "$ip4")\",\"state\":\"$(esc "$st")\"}"
  done
fi
printf '{"model":"%s","hostname":"%s","os_pretty":"%s","debian_version":"%s","kernel":"%s","arch":"%s","ram_total_mb":%s,"disk_root_total_kb":%s,"disk_root_avail_kb":%s,"interfaces":[%s]}\n' \
  "$(esc "$model")" "$(esc "$hn")" "$(esc "$os_pretty")" "$(esc "$deb_ver")" "$(esc "$kernel")" "$(esc "$arch")" "$ram_mb" "$disk_tot" "$disk_avail" "$ifaces"
"#;

#[derive(Deserialize)]
struct RawIface {
    name: String,
    ipv4: String,
    state: String,
}

#[derive(Deserialize)]
struct RawInventory {
    model: String,
    hostname: String,
    os_pretty: String,
    debian_version: String,
    kernel: String,
    arch: String,
    ram_total_mb: u64,
    disk_root_total_kb: u64,
    disk_root_avail_kb: u64,
    #[serde(default)]
    interfaces: Vec<RawIface>,
}

/// Parse the JSON emitted by [`INVENTORY_SCRIPT`] and resolve the board id via `boards`.
pub fn parse_inventory_json(raw: &str, boards: &BoardDb) -> Result<DeviceInventory, serde_json::Error> {
    let line = raw
        .lines()
        .map(str::trim)
        .rfind(|l| l.starts_with('{') && l.ends_with('}'))
        .unwrap_or_else(|| raw.trim());
    let parsed: RawInventory = serde_json::from_str(line)?;
    let model = (!parsed.model.trim().is_empty()).then(|| parsed.model.trim().to_owned());
    let board_id = model.as_deref().and_then(|m| boards.identify(m)).map(|b| b.id.clone());
    let os_pretty = (!parsed.os_pretty.trim().is_empty()).then(|| parsed.os_pretty.trim().to_owned());
    let debian_version = parsed.debian_version.trim().parse::<u32>().ok();
    let arch = Arch::from_uname(&parsed.arch);
    let to_gb = |kb: u64| ((kb as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0;
    let interfaces = parsed
        .interfaces
        .into_iter()
        .map(|i| NetInterface {
            name: i.name,
            ipv4: (!i.ipv4.trim().is_empty()).then(|| i.ipv4.trim().to_owned()),
            state: i.state,
        })
        .collect();

    Ok(DeviceInventory {
        model,
        board_id,
        hostname: parsed.hostname.trim().to_owned(),
        os_pretty,
        debian_version,
        kernel: parsed.kernel.trim().to_owned(),
        arch,
        ram_total_mb: parsed.ram_total_mb,
        disk_root_total_gb: to_gb(parsed.disk_root_total_kb),
        disk_root_avail_gb: to_gb(parsed.disk_root_avail_kb),
        interfaces,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pi_zero_2_w_trixie_output() {
        let sample = r#"{"model":"Raspberry Pi Zero 2 W Rev 1.0","hostname":"RP","os_pretty":"Debian GNU/Linux 13 (trixie)","debian_version":"13","kernel":"6.18.65+rpt-rpi-v8","arch":"aarch64","ram_total_mb":415,"disk_root_total_kb":61865984,"disk_root_avail_kb":56623104,"interfaces":[{"name":"wlan0","ipv4":"10.59.186.77/24","state":"up"},{"name":"usb0","ipv4":"10.55.0.1/24","state":"up"},{"name":"uap0","ipv4":"192.168.4.1/24","state":"up"}]}"#;
        let inv = parse_inventory_json(sample, BoardDb::builtin()).unwrap();
        assert_eq!(inv.board_id.as_deref(), Some("pi-zero-2-w"));
        assert_eq!(inv.hostname, "RP");
        assert_eq!(inv.debian_version, Some(13));
        assert_eq!(inv.arch, Some(Arch::Aarch64));
        assert_eq!(inv.ram_total_mb, 415);
        assert_eq!(inv.interfaces.len(), 3);
        assert_eq!(inv.interfaces[1].ipv4.as_deref(), Some("10.55.0.1/24"));
    }
}
