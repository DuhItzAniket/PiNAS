//! PiNAS device discovery: USB gadget endpoints, mDNS, hostname resolution, and subnet probes.

use mdns_sd::{ServiceDaemon, ServiceEvent};
use pinas_protocol::{DiscoveredCandidate, Endpoint, EndpointKind};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

/// How a candidate was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// mDNS / Bonjour announcement.
    Mdns,
    /// Well-known PiNAS USB gadget address.
    UsbGadget,
    /// Well-known PiNAS hotspot address.
    AccessPoint,
    /// Hostname typed by the user.
    Hostname,
    /// Subnet sweep.
    Sweep,
}

impl Source {
    /// Canonical string identifier for UI / protocol payloads.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mdns => "mdns",
            Self::UsbGadget => "usb_gadget",
            Self::AccessPoint => "ap",
            Self::Hostname => "hostname",
            Self::Sweep => "sweep",
        }
    }
}

/// A possible Pi found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Endpoint to try.
    pub endpoint: Endpoint,
    /// Discovery source.
    pub source: Source,
    /// Advertised name, if any.
    pub name: Option<String>,
}

/// Default USB (RNDIS) address configured by the `usb-gadget-ethernet` recipe.
pub const USB_RNDIS_ADDR: &str = "10.55.0.1";
/// Default USB (CDC-ECM) address configured by the `usb-gadget-ethernet` recipe.
pub const USB_ECM_ADDR: &str = "10.55.1.1";
/// Default hotspot address configured by the `wifi-access-point` recipe.
pub const AP_ADDR: &str = "192.168.4.1";

/// Addresses worth probing before any network scan: PiNAS USB gadget and hotspot defaults.
pub fn well_known_candidates() -> Vec<Candidate> {
    let mk = |host: &str, kind, priority, source| Candidate {
        endpoint: Endpoint { kind, host: host.to_owned(), port: 22, priority },
        source,
        name: None,
    };
    vec![
        mk(USB_RNDIS_ADDR, EndpointKind::Usb, 10, Source::UsbGadget),
        mk(USB_ECM_ADDR, EndpointKind::Usb, 11, Source::UsbGadget),
        mk(AP_ADDR, EndpointKind::Ap, 30, Source::AccessPoint),
    ]
}

/// Candidate hostnames for a user-supplied name: as typed, plus `.local` (mDNS).
pub fn hostname_variants(name: &str) -> Vec<String> {
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() {
        return vec![];
    }
    if name.ends_with(".local") || name.parse::<IpAddr>().is_ok() || name.contains('.') {
        vec![name.to_owned()]
    } else {
        vec![name.to_owned(), format!("{name}.local")]
    }
}

/// Options controlling a discovery pass.
#[derive(Debug, Clone)]
pub struct DiscoverOptions {
    /// Optional hostname or IP to probe explicitly (e.g. `RP`).
    pub hostname: Option<String>,
    /// How long to listen for mDNS `_ssh._tcp` / `_workstation._tcp` replies.
    pub mdns_duration: Duration,
    /// Per-host TCP port 22 probe timeout.
    pub tcp_timeout: Duration,
    /// Optional `/24` prefix (e.g. `"192.168.1"`) to sweep `.1..=254` on port 22.
    pub subnet_prefix: Option<String>,
}

impl Default for DiscoverOptions {
    fn default() -> Self {
        Self {
            hostname: None,
            mdns_duration: Duration::from_millis(1200),
            tcp_timeout: Duration::from_millis(500),
            subnet_prefix: None,
        }
    }
}

/// Return `true` if `host:port` accepts a TCP connection within `timeout`.
pub async fn tcp_probe(host: &str, port: u16, timeout: Duration) -> bool {
    matches!(tokio::time::timeout(timeout, TcpStream::connect((host, port))).await, Ok(Ok(_)))
}

/// Discover reachable Raspberry Pi SSH endpoints via USB, mDNS, hostname, and optional sweep.
pub async fn discover(opts: DiscoverOptions) -> Vec<DiscoveredCandidate> {
    let tcp_timeout = opts.tcp_timeout;

    // 1. Probe well-known USB/AP addresses, hostname variants, and mDNS concurrently.
    let mut probe_tasks = Vec::new();
    for c in well_known_candidates() {
        probe_tasks.push(tokio::spawn(async move {
            let reachable = tcp_probe(&c.endpoint.host, c.endpoint.port, tcp_timeout).await;
            DiscoveredCandidate {
                host: c.endpoint.host,
                port: c.endpoint.port,
                kind: c.endpoint.kind,
                source: c.source.as_str().to_owned(),
                name: c.name,
                reachable,
            }
        }));
    }

    if let Some(ref hn) = opts.hostname {
        for variant in hostname_variants(hn) {
            probe_tasks.push(tokio::spawn(async move {
                let reachable = tcp_probe(&variant, 22, tcp_timeout).await;
                DiscoveredCandidate {
                    host: variant.clone(),
                    port: 22,
                    kind: EndpointKind::Lan,
                    source: Source::Hostname.as_str().to_owned(),
                    name: Some(variant),
                    reachable,
                }
            }));
        }
    }

    let mdns_duration = opts.mdns_duration;
    let mdns_task = tokio::task::spawn_blocking(move || browse_mdns(mdns_duration));

    let sweep_task = opts.subnet_prefix.clone().map(|prefix| {
        tokio::spawn(async move { sweep_subnet(&prefix, tcp_timeout.min(Duration::from_millis(400))).await })
    });

    let mut raw = Vec::new();
    for t in probe_tasks {
        if let Ok(c) = t.await
            && c.reachable
        {
            raw.push(c);
        }
    }

    if let Ok(mdns_hits) = mdns_task.await {
        let mut checks = Vec::new();
        for mut c in mdns_hits {
            checks.push(tokio::spawn(async move {
                c.reachable = tcp_probe(&c.host, c.port, tcp_timeout).await;
                c
            }));
        }
        for ch in checks {
            if let Ok(c) = ch.await
                && c.reachable
            {
                raw.push(c);
            }
        }
    }

    if let Some(st) = sweep_task
        && let Ok(hits) = st.await
    {
        raw.extend(hits);
    }

    deduplicate(raw)
}

fn browse_mdns(duration: Duration) -> Vec<DiscoveredCandidate> {
    if duration.is_zero() {
        return vec![];
    }
    let Ok(daemon) = ServiceDaemon::new() else {
        tracing::warn!("could not start mDNS daemon");
        return vec![];
    };

    let mut receivers = Vec::new();
    for service in ["_ssh._tcp.local.", "_workstation._tcp.local."] {
        if let Ok(rx) = daemon.browse(service) {
            receivers.push(rx);
        }
    }

    let mut found = Vec::new();
    let deadline = std::time::Instant::now() + duration;
    while std::time::Instant::now() < deadline {
        for rx in &receivers {
            while let Ok(ev) = rx.try_recv() {
                if let ServiceEvent::ServiceResolved(info) = ev {
                    let host = info.host.trim_end_matches('.').to_owned();
                    let label = info
                        .fullname
                        .split('.')
                        .next()
                        .map(|s| s.split('[').next().unwrap_or(s).trim().to_owned())
                        .filter(|s| !s.is_empty());
                    let port = if info.port == 0 { 22 } else { info.port };
                    let ipv4 =
                        info.addresses.iter().find(|a| a.is_ipv4()).map(|a| a.to_ip_addr().to_string());
                    let target_host = preferred_mdns_host(&host, ipv4.as_deref());
                    let label = label.or_else(|| (!host.is_empty()).then_some(host));
                    if !target_host.is_empty() {
                        found.push(DiscoveredCandidate {
                            host: target_host,
                            port,
                            kind: EndpointKind::Lan,
                            source: Source::Mdns.as_str().to_owned(),
                            name: label,
                            reachable: false,
                        });
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let _ = daemon.shutdown();
    found
}

async fn sweep_subnet(prefix: &str, timeout: Duration) -> Vec<DiscoveredCandidate> {
    let clean = prefix.trim().trim_end_matches('.');
    if clean.split('.').count() != 3 {
        return vec![];
    }
    let sem = Arc::new(Semaphore::new(64));
    let mut handles = Vec::with_capacity(254);
    for last in 1..=254u8 {
        let host = format!("{clean}.{last}");
        let sem = Arc::clone(&sem);
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await.ok()?;
            if tcp_probe(&host, 22, timeout).await {
                Some(DiscoveredCandidate {
                    host,
                    port: 22,
                    kind: EndpointKind::Lan,
                    source: Source::Sweep.as_str().to_owned(),
                    name: None,
                    reachable: true,
                })
            } else {
                None
            }
        }));
    }
    let mut out = Vec::new();
    for h in handles {
        if let Ok(Some(c)) = h.await {
            out.push(c);
        }
    }
    out
}

/// Pick the best connectable host from an mDNS resolution.
///
/// Prefers a resolved IPv4 literal over a `.local` hostname so platforms
/// without libc mDNS resolution (such as Android) can connect directly.
pub fn preferred_mdns_host(hostname: &str, ipv4: Option<&str>) -> String {
    if let Some(ip) = ipv4.map(str::trim).filter(|s| !s.is_empty()) {
        return ip.to_owned();
    }
    hostname.trim().to_owned()
}

/// Deduplicate candidates by `(lowercase host, port)`, preserving higher-priority sources
/// (`usb_gadget` > `ap` > `hostname` > `mdns` > `sweep`).
pub fn deduplicate(items: Vec<DiscoveredCandidate>) -> Vec<DiscoveredCandidate> {
    let rank = |c: &DiscoveredCandidate| match c.source.as_str() {
        "usb_gadget" => 0u8,
        "ap" => 1,
        "hostname" => 2,
        "mdns" => 3,
        _ => 4,
    };

    let mut map: BTreeMap<(String, u16), DiscoveredCandidate> = BTreeMap::new();
    for item in items {
        let key = (item.host.to_ascii_lowercase(), item.port);
        match map.get_mut(&key) {
            None => {
                map.insert(key, item);
            }
            Some(existing) => {
                if existing.name.is_none() && item.name.is_some() {
                    existing.name = item.name.clone();
                }
                if rank(&item) < rank(existing) {
                    let merged_name = item.name.clone().or_else(|| existing.name.clone());
                    *existing = item;
                    existing.name = merged_name;
                }
            }
        }
    }

    let mut out: Vec<_> = map.into_values().collect();
    out.sort_by_key(|c| (rank(c), c.host.to_ascii_lowercase(), c.port));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn well_known_sorted_by_priority() {
        let c = well_known_candidates();
        assert_eq!(c[0].endpoint.host, USB_RNDIS_ADDR);
        assert!(c.windows(2).all(|w| w[0].endpoint.priority <= w[1].endpoint.priority));
    }

    #[test]
    fn hostnames() {
        assert_eq!(hostname_variants("RP"), vec!["RP", "RP.local"]);
        assert_eq!(hostname_variants("rp.local"), vec!["rp.local"]);
        assert_eq!(hostname_variants("10.59.186.77"), vec!["10.59.186.77"]);
        assert!(hostname_variants("  ").is_empty());
    }

    #[test]
    fn deduplicates_case_insensitively_and_merges_name() {
        let items = vec![
            DiscoveredCandidate {
                host: "rp.local".into(),
                port: 22,
                kind: EndpointKind::Lan,
                source: "mdns".into(),
                name: Some("RP".into()),
                reachable: true,
            },
            DiscoveredCandidate {
                host: "RP.local".into(),
                port: 22,
                kind: EndpointKind::Lan,
                source: "hostname".into(),
                name: None,
                reachable: true,
            },
            DiscoveredCandidate {
                host: USB_RNDIS_ADDR.into(),
                port: 22,
                kind: EndpointKind::Usb,
                source: "usb_gadget".into(),
                name: None,
                reachable: true,
            },
        ];
        let out = deduplicate(items);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].source, "usb_gadget");
        assert_eq!(out[1].source, "hostname");
        assert_eq!(out[1].name.as_deref(), Some("RP"));
    }

    #[test]
    fn preferred_mdns_host_prefers_ipv4() {
        assert_eq!(preferred_mdns_host("rp.local", Some("10.59.186.77")), "10.59.186.77");
        assert_eq!(preferred_mdns_host("rp.local", None), "rp.local");
        assert_eq!(preferred_mdns_host("rp.local", Some("  ")), "rp.local");
    }

    #[tokio::test]
    async fn tcp_probe_detects_open_and_closed_ports() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(tcp_probe("127.0.0.1", port, Duration::from_secs(1)).await);
        drop(listener);
        assert!(!tcp_probe("127.0.0.1", port, Duration::from_millis(200)).await);
    }
}
