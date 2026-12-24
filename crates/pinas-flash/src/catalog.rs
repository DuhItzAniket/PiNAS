//! Official Raspberry Pi OS image catalog fetcher (pure-Rust HTTPS via `rustls` + `ring`)
//! with board-aware filtering and a curated offline fallback catalog.

use pinas_protocol::OsImageEntry;
use serde::Deserialize;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

/// Official Raspberry Pi Imager v4 OS list JSON.
pub const OFFICIAL_OS_LIST_URL: &str = "https://downloads.raspberrypi.com/os_list_imagingutility_v4.json";

#[derive(Deserialize)]
struct RawCatalog {
    #[serde(default)]
    os_list: Vec<RawOsItem>,
}

#[derive(Deserialize)]
struct RawOsItem {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    extract_size: Option<u64>,
    #[serde(default)]
    extract_sha256: Option<String>,
    #[serde(default)]
    image_download_size: Option<u64>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    init_format: Option<String>,
    #[serde(default)]
    devices: Vec<String>,
    #[serde(default)]
    subitems: Vec<RawOsItem>,
}

/// Curated offline fallback catalog shown when downloads.raspberrypi.com cannot be reached.
pub fn builtin_fallback_catalog() -> Vec<OsImageEntry> {
    vec![
        OsImageEntry {
            id: "raspios-trixie-arm64-lite".into(),
            name: "Raspberry Pi OS Lite (64-bit)".into(),
            description: "Minimal headless Debian 13 (trixie) — recommended for PiNAS, NAS, and AI agents.".into(),
            url: "https://downloads.raspberrypi.com/raspios_lite_arm64/images/raspios_lite_arm64-latest/raspios_lite_arm64.img.xz".into(),
            extract_size: Some(2_800_000_000),
            extract_sha256: None,
            download_size: Some(450_000_000),
            release_date: None,
            init_format: Some("cloudinit-rpi".into()),
            devices: vec!["pi5-64bit".into(), "pi4-64bit".into(), "pi3-64bit".into()],
            recommended: true,
        },
        OsImageEntry {
            id: "raspios-trixie-arm64".into(),
            name: "Raspberry Pi OS (64-bit)".into(),
            description: "Standard desktop Raspberry Pi OS for Pi Zero 2 W, Pi 3, Pi 4, and Pi 5.".into(),
            url: "https://downloads.raspberrypi.com/raspios_arm64/images/raspios_arm64-latest/raspios_arm64.img.xz".into(),
            extract_size: Some(5_600_000_000),
            extract_sha256: None,
            download_size: Some(1_150_000_000),
            release_date: None,
            init_format: Some("cloudinit-rpi".into()),
            devices: vec!["pi5-64bit".into(), "pi4-64bit".into(), "pi3-64bit".into()],
            recommended: false,
        },
        OsImageEntry {
            id: "raspios-trixie-armhf-lite".into(),
            name: "Raspberry Pi OS Lite (32-bit)".into(),
            description: "Minimal headless 32-bit image compatible with every Pi, including Pi Zero / Zero W (ARMv6).".into(),
            url: "https://downloads.raspberrypi.com/raspios_lite_armhf/images/raspios_lite_armhf-latest/raspios_lite_armhf.img.xz".into(),
            extract_size: Some(2_200_000_000),
            extract_sha256: None,
            download_size: Some(400_000_000),
            release_date: None,
            init_format: Some("cloudinit-rpi".into()),
            devices: vec!["pi5-32bit".into(), "pi4-32bit".into(), "pi3-32bit".into(), "pi2-32bit".into(), "pi1-32bit".into()],
            recommended: false,
        },
    ]
}

fn board_device_tags(board_id: &str) -> &'static [&'static str] {
    match board_id {
        "pi-5" | "pi-500" | "cm5" => &["pi5-64bit", "pi5-32bit"],
        "pi-4-b" | "pi-400" | "cm4" | "cm4s" => &["pi4-64bit", "pi4-32bit"],
        "pi-zero-2-w" | "pi-3-b" | "pi-3-b-plus" | "pi-3-a-plus" => &["pi3-64bit", "pi3-32bit"],
        "pi-2-b" => &["pi2-32bit"],
        "pi-zero" | "pi-zero-w" | "pi-1-b-plus" => &["pi1-32bit"],
        _ => &[],
    }
}

/// Parse Raspberry Pi's official OS list JSON, flatten nested `subitems`, and filter by `board_id`.
pub fn parse_os_list_json(raw: &str, board_id: Option<&str>) -> Result<Vec<OsImageEntry>, serde_json::Error> {
    let cat: RawCatalog = serde_json::from_str(raw)?;
    let mut flat = Vec::new();
    flatten_items(&cat.os_list, &mut flat);

    let tags = board_id.map(board_device_tags).unwrap_or(&[]);
    let mut out: Vec<OsImageEntry> = flat
        .into_iter()
        .filter(|e| {
            tags.is_empty() || e.devices.is_empty() || e.devices.iter().any(|d| tags.iter().any(|t| d == t))
        })
        .collect();

    for e in &mut out {
        let lower = e.name.to_ascii_lowercase();
        e.recommended = lower.contains("raspberry pi os lite")
            && (if tags.iter().any(|t| t.ends_with("64bit")) {
                lower.contains("64-bit")
            } else {
                lower.contains("32-bit")
            });
    }
    out.sort_by_key(|e| (!e.recommended, e.name.clone()));
    Ok(out)
}

fn flatten_items(items: &[RawOsItem], out: &mut Vec<OsImageEntry>) {
    for item in items {
        if let Some(ref url) = item.url {
            let id = slugify(&item.name);
            out.push(OsImageEntry {
                id,
                name: item.name.clone(),
                description: item.description.clone(),
                url: url.clone(),
                extract_size: item.extract_size,
                extract_sha256: item.extract_sha256.clone(),
                download_size: item.image_download_size,
                release_date: item.release_date.clone(),
                init_format: item.init_format.clone(),
                devices: item.devices.clone(),
                recommended: false,
            });
        }
        if !item.subitems.is_empty() {
            flatten_items(&item.subitems, out);
        }
    }
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// Fetch the live official OS catalog over pure-Rust HTTPS (falling back to [`builtin_fallback_catalog`] offline).
/// Returns `(entries, is_live)`.
pub async fn fetch_os_catalog(board_id: Option<&str>) -> (Vec<OsImageEntry>, bool) {
    if let Ok(json) = https_get_text(OFFICIAL_OS_LIST_URL, 3).await
        && let Ok(list) = parse_os_list_json(&json, board_id)
        && !list.is_empty()
    {
        return (list.into_iter().take(25).collect(), true);
    }
    let tags = board_id.map(board_device_tags).unwrap_or(&[]);
    let filtered = builtin_fallback_catalog()
        .into_iter()
        .filter(|e| tags.is_empty() || e.devices.iter().any(|d| tags.iter().any(|t| d == t)))
        .collect();
    (filtered, false)
}

/// Minimal pure-Rust HTTPS GET helper (follows up to `max_redirects`, `ring` + `webpki-roots`).
pub(crate) async fn https_get_text(url: &str, max_redirects: u8) -> Result<String, String> {
    let bytes = https_get_bytes(url, max_redirects).await?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

pub(crate) async fn https_get_bytes(url: &str, max_redirects: u8) -> Result<Vec<u8>, String> {
    let mut cur = url.to_owned();
    for _ in 0..=max_redirects {
        let (host, port, path) = split_https_url(&cur)?;
        let tcp = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            TcpStream::connect((host.as_str(), port)),
        )
        .await
        .map_err(|_| "HTTPS connect timed out".to_owned())?
        .map_err(|e| e.to_string())?;
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        // ADR-0002: deliberately pin rustls to `ring` so Android/iOS cross-compile without CMake/aws-lc-rs.
        #[allow(deprecated)]
        let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
        let cfg = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = TlsConnector::from(Arc::new(cfg));
        let server_name = ServerName::try_from(host.clone()).map_err(|_| format!("invalid host `{host}`"))?;
        let mut tls = connector.connect(server_name, tcp).await.map_err(|e| e.to_string())?;
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: PiNAS/0.0.1\r\nConnection: close\r\n\r\n"
        );
        tls.write_all(req.as_bytes()).await.map_err(|e| e.to_string())?;
        tls.flush().await.map_err(|e| e.to_string())?;

        let mut raw = Vec::new();
        tokio::time::timeout(std::time::Duration::from_secs(20), tls.read_to_end(&mut raw))
            .await
            .map_err(|_| "HTTPS read timed out".to_owned())?
            .map_err(|e| e.to_string())?;

        let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
            return Err("malformed HTTP response".into());
        };
        let head = String::from_utf8_lossy(&raw[..split]);
        let body = &raw[split + 4..];
        let mut lines = head.lines();
        let status_line = lines.next().unwrap_or("");
        let status: u16 = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut location = None;
        let mut chunked = false;
        for l in lines {
            let lower = l.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("location:") {
                location = Some(l[l.len() - rest.len()..].trim().to_owned());
            } else if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
                chunked = true;
            }
        }
        if matches!(status, 301 | 302 | 303 | 307 | 308)
            && let Some(loc) = location
        {
            cur = loc;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("HTTP {status}"));
        }
        return if chunked { decode_chunked(body) } else { Ok(body.to_vec()) };
    }
    Err("too many redirects".into())
}

pub(crate) fn split_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest =
        url.strip_prefix("https://").ok_or_else(|| format!("only https:// URLs are supported: {url}"))?;
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{p}")),
        None => (rest, "/".to_owned()),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, ps)) => (h.to_owned(), ps.parse::<u16>().map_err(|_| "bad port".to_owned())?),
        None => (authority.to_owned(), 443),
    };
    Ok((host, port, path))
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let size_s = String::from_utf8_lossy(&data[..pos]);
        let hex = size_s.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16).map_err(|_| "bad chunk size".to_owned())?;
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            return Err("truncated chunk".into());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_official_os_list_json_and_filters_by_board() {
        let json = r#"{
            "os_list": [
                {
                    "name": "Raspberry Pi OS (64-bit)",
                    "description": "Desktop",
                    "url": "https://downloads.raspberrypi.com/desktop64.img.xz",
                    "devices": ["pi5-64bit", "pi4-64bit", "pi3-64bit"]
                },
                {
                    "name": "Other OS",
                    "subitems": [
                        {
                            "name": "Raspberry Pi OS Lite (64-bit)",
                            "description": "Lite 64",
                            "url": "https://downloads.raspberrypi.com/lite64.img.xz",
                            "init_format": "cloudinit-rpi",
                            "devices": ["pi5-64bit", "pi4-64bit", "pi3-64bit"]
                        },
                        {
                            "name": "Raspberry Pi OS Lite (32-bit)",
                            "description": "Lite 32",
                            "url": "https://downloads.raspberrypi.com/lite32.img.xz",
                            "devices": ["pi1-32bit", "pi2-32bit", "pi3-32bit"]
                        }
                    ]
                }
            ]
        }"#;
        let z2w = parse_os_list_json(json, Some("pi-zero-2-w")).unwrap();
        assert_eq!(z2w.len(), 3);
        assert!(z2w[0].recommended);
        assert_eq!(z2w[0].name, "Raspberry Pi OS Lite (64-bit)");

        let pi_zero = parse_os_list_json(json, Some("pi-zero")).unwrap();
        assert_eq!(pi_zero.len(), 1);
        assert_eq!(pi_zero[0].name, "Raspberry Pi OS Lite (32-bit)");
        assert!(pi_zero[0].recommended);
    }
}
