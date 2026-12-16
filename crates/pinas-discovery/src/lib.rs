//! PiNAS device discovery.
//!
//! Phase 1 adds mDNS browsing (`mdns-sd`) for `_ssh._tcp` / `_workstation._tcp`,
//! hostname resolution, and an optional /24 TCP:22 sweep. Results stream into the
//! onboarding wizard as [`Candidate`]s.

use pinas_protocol::{Endpoint, EndpointKind};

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
    if name.ends_with(".local") || name.parse::<std::net::IpAddr>().is_ok() || name.contains('.') {
        vec![name.to_owned()]
    } else {
        vec![name.to_owned(), format!("{name}.local")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
