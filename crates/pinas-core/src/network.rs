//! Network Center helpers: interface/Wi-Fi/hotspot parsing and hotspot QR SVG generation.

use pinas_protocol::{HotspotClient, HotspotInfo, NetInterface, WifiNetwork, WifiProfile};
use qrcodegen::{QrCode, QrCodeEcc};
use std::collections::HashMap;

/// Parse `ip -br a` output into [`NetInterface`] entries.
pub fn parse_ip_brief(output: &str) -> Vec<NetInterface> {
    let mut out = Vec::new();
    for line in output.lines() {
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let Some(state) = parts.next() else { continue };
        let clean_name = name.split('@').next().unwrap_or(name).to_owned();
        if clean_name == "lo" {
            continue;
        }
        let ipv4 = parts
            .find(|tok| tok.contains('.') && tok.contains('/'))
            .map(|cidr| cidr.split('/').next().unwrap_or(cidr).to_owned());
        out.push(NetInterface { name: clean_name, ipv4, state: state.to_owned() });
    }
    out
}

/// Split NetworkManager terse (`-t`) lines respecting backslash-escaped colons (`\:`).
pub fn split_nm_terse(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                cur.push(next);
            }
        } else if ch == ':' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur);
    fields
}

/// Parse `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY,FREQ dev wifi list`.
pub fn parse_wifi_scan(output: &str) -> Vec<WifiNetwork> {
    let mut by_ssid: HashMap<String, WifiNetwork> = HashMap::new();
    for line in output.lines() {
        let fields = split_nm_terse(line.trim());
        if fields.len() < 5 {
            continue;
        }
        let ssid = fields[1].trim();
        if ssid.is_empty() {
            continue;
        }
        let in_use = fields[0].trim() == "*";
        let signal = fields[2].trim().parse::<u8>().unwrap_or(0).min(100);
        let security = if fields[3].trim().is_empty() { "open".into() } else { fields[3].trim().to_owned() };
        let freq = fields[4].trim().to_owned();
        let cand = WifiNetwork { ssid: ssid.to_owned(), signal, security, freq, in_use };
        by_ssid
            .entry(ssid.to_owned())
            .and_modify(|existing| {
                if cand.in_use || (!existing.in_use && cand.signal > existing.signal) {
                    *existing = cand.clone();
                }
            })
            .or_insert(cand);
    }
    let mut list: Vec<WifiNetwork> = by_ssid.into_values().collect();
    list.sort_by(|a, b| b.in_use.cmp(&a.in_use).then_with(|| b.signal.cmp(&a.signal)));
    list
}

/// Parse `nmcli -t -f NAME,TYPE,DEVICE con show` filtered to `802-11-wireless`.
pub fn parse_wifi_profiles(output: &str) -> Vec<WifiProfile> {
    let mut profiles = Vec::new();
    for line in output.lines() {
        let fields = split_nm_terse(line.trim());
        if fields.len() < 3 || fields[1] != "802-11-wireless" {
            continue;
        }
        let dev = fields[2].trim();
        let active = !dev.is_empty() && dev != "--";
        profiles.push(WifiProfile {
            name: fields[0].clone(),
            device: active.then(|| dev.to_owned()),
            active,
        });
    }
    profiles
}

/// Parse `iw dev <iface> station dump` output into [`HotspotClient`] rows.
pub fn parse_iw_stations(output: &str) -> Vec<HotspotClient> {
    let mut clients = Vec::new();
    let mut cur_mac: Option<String> = None;
    let mut cur_sig: Option<i32> = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Station ") {
            if let Some(mac) = cur_mac.take() {
                clients.push(HotspotClient { mac, signal_dbm: cur_sig.take(), ip: None, hostname: None });
            }
            cur_mac = rest.split_whitespace().next().map(str::to_owned);
        } else if let Some(rest) = trimmed.strip_prefix("signal:") {
            cur_sig = rest.split_whitespace().next().and_then(|v| v.parse::<i32>().ok());
        }
    }
    if let Some(mac) = cur_mac {
        clients.push(HotspotClient { mac, signal_dbm: cur_sig, ip: None, hostname: None });
    }
    clients
}

/// Escape special characters for a `WIFI:` QR payload (`\`, `;`, `,`, `:`, `"`).
pub fn escape_wifi_qr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Render a `WIFI:T:WPA;S:<ssid>;P:<psk>;;` QR code as a self-contained inline SVG.
pub fn hotspot_qr_svg(ssid: &str, psk: Option<&str>) -> Option<String> {
    if ssid.trim().is_empty() {
        return None;
    }
    let payload = match psk.filter(|p| !p.is_empty()) {
        Some(p) => format!("WIFI:T:WPA;S:{};P:{};;", escape_wifi_qr(ssid), escape_wifi_qr(p)),
        None => format!("WIFI:T:nopass;S:{};;", escape_wifi_qr(ssid)),
    };
    let qr = QrCode::encode_text(&payload, QrCodeEcc::Medium).ok()?;
    let border = 2_i32;
    let size = qr.size() + border * 2;
    let mut d = String::new();
    for y in 0..qr.size() {
        for x in 0..qr.size() {
            if qr.get_module(x, y) {
                d.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\" class=\"qr-svg\"><rect width=\"{size}\" height=\"{size}\" fill=\"#ffffff\"/><path d=\"{d}\" fill=\"#121015\"/></svg>"
    ))
}

/// Build a [`HotspotInfo`] struct from parsed fields and optional PSK (PSK itself is never returned).
pub fn build_hotspot_info(
    interface: String,
    connection_name: String,
    ssid: String,
    channel: Option<u32>,
    ip: Option<String>,
    psk: Option<&str>,
    clients: Vec<HotspotClient>,
) -> HotspotInfo {
    let qr_svg = hotspot_qr_svg(&ssid, psk);
    HotspotInfo { interface, connection_name, ssid, channel, ip, clients, qr_svg }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ip_brief_and_nmcli() {
        let ip = "lo UNKNOWN 127.0.0.1/8 ::1/128\nusb0 UP 10.55.0.1/24 fe80::1/64\nuap0 UP 192.168.4.1/24\nwlan0 DOWN\n";
        let ifaces = parse_ip_brief(ip);
        assert_eq!(ifaces.len(), 3);
        assert_eq!(ifaces[0].name, "usb0");
        assert_eq!(ifaces[0].ipv4.as_deref(), Some("10.55.0.1"));
        assert_eq!(ifaces[2].ipv4, None);

        let scan = " :Home\\:Net:52:WPA2:2437 MHz\n*:Home\\:Net:78:WPA2:2462 MHz\n :OpenCafe:40::2412 MHz\n";
        let nets = parse_wifi_scan(scan);
        assert_eq!(nets.len(), 2);
        assert_eq!(nets[0].ssid, "Home:Net");
        assert!(nets[0].in_use);
        assert_eq!(nets[0].signal, 78);
        assert_eq!(nets[1].security, "open");

        let cons = "pinas-ap:802-11-wireless:uap0\nhome:802-11-wireless:--\nusb-rndis:802-3-ethernet:usb0\n";
        let profs = parse_wifi_profiles(cons);
        assert_eq!(profs.len(), 2);
        assert!(profs[0].active);
        assert!(!profs[1].active);
    }

    #[test]
    fn parses_stations_and_generates_qr() {
        let dump = "Station aa:bb:cc:dd:ee:ff (on uap0)\n\tsignal:\t-52 [-52] dBm\nStation 11:22:33:44:55:66 (on uap0)\n\tsignal:\t-68 dBm\n";
        let st = parse_iw_stations(dump);
        assert_eq!(st.len(), 2);
        assert_eq!(st[0].mac, "aa:bb:cc:dd:ee:ff");
        assert_eq!(st[0].signal_dbm, Some(-52));

        let svg = hotspot_qr_svg("RP-AP", Some("Pass;word:1")).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("<path d="));
        assert!(!svg.contains("Pass;word:1"));
    }

    #[test]
    fn hostile_network_inputs_never_panic() {
        for garbage in ["", "   ", "::::", "\\", "Station", "signal:", "lo UNKNOWN\n", "\x00\n\t"] {
            let _ = parse_ip_brief(garbage);
            let _ = parse_wifi_scan(garbage);
            let _ = parse_wifi_profiles(garbage);
            let _ = parse_iw_stations(garbage);
        }
        let escaped = escape_wifi_qr(r#"a\b;c,d:e"f"#);
        assert_eq!(escaped, r#"a\\b\;c\,d\:e\"f"#);
    }
}
