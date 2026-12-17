//! Shared PiNAS types.
//!
//! This crate is **I/O-free** and must compile to `wasm32-unknown-unknown`, so the
//! Leptos UI and the native backend share one definition of every IPC payload.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable identifier of a device profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeviceId(pub Uuid);

/// Identifier of a long-running job (recipe run, package install, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobId(pub Uuid);

/// CPU architecture as reported by `uname -m` on the Pi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    /// ARMv6 (Pi 1, Zero, Zero W): 32-bit only.
    Armv6,
    /// ARMv7 (32-bit OS on Pi 2/3/4/Zero 2).
    Armv7,
    /// 64-bit ARM.
    Aarch64,
    /// x86_64 (dev containers, generic SBCs).
    X86_64,
}

impl Arch {
    /// Parse the output of `uname -m`.
    pub fn from_uname(machine: &str) -> Option<Self> {
        match machine.trim() {
            "armv6l" | "armv6" => Some(Self::Armv6),
            "armv7l" | "armv7" | "armhf" => Some(Self::Armv7),
            "aarch64" | "arm64" => Some(Self::Aarch64),
            "x86_64" | "amd64" => Some(Self::X86_64),
            _ => None,
        }
    }

    /// Canonical lowercase name (matches the serde representation).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Armv6 => "armv6",
            Self::Armv7 => "armv7",
            Self::Aarch64 => "aarch64",
            Self::X86_64 => "x86_64",
        }
    }
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Tri-state support level for a board capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    /// Available on every unit of this board.
    Yes,
    /// Not available.
    No,
    /// Depends on carrier board, variant, or is untested.
    Depends,
}

/// Hardware capabilities that recipes can require.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// USB device/OTG controller usable as a network gadget.
    UsbGadget,
    /// On-board Wi-Fi.
    Wifi,
    /// Wi-Fi client and access point at the same time.
    WifiConcurrentAp,
    /// Wired Ethernet.
    Ethernet,
    /// PCIe NVMe storage.
    Nvme,
}

impl Capability {
    /// All capabilities, in display order.
    pub const ALL: [Capability; 5] = [
        Capability::UsbGadget,
        Capability::Wifi,
        Capability::WifiConcurrentAp,
        Capability::Ethernet,
        Capability::Nvme,
    ];

    /// Canonical snake_case name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UsbGadget => "usb_gadget",
            Self::Wifi => "wifi",
            Self::WifiConcurrentAp => "wifi_concurrent_ap",
            Self::Ethernet => "ethernet",
            Self::Nvme => "nvme",
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Capability {
    type Err = UnknownVariant;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL.into_iter().find(|c| c.as_str() == s).ok_or_else(|| UnknownVariant(s.to_owned()))
    }
}

/// Returned when parsing an unknown enum variant from text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownVariant(pub String);

impl fmt::Display for UnknownVariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown variant `{}`", self.0)
    }
}

impl std::error::Error for UnknownVariant {}

/// How a device can be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndpointKind {
    /// USB gadget link (RNDIS / ECM).
    Usb,
    /// Home/LAN network.
    Lan,
    /// The Pi's own Wi-Fi access point.
    Ap,
    /// Overlay network such as Tailscale (post-1.0).
    Remote,
}

/// A concrete address at which a device may be reachable over SSH.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoint {
    /// Kind of link.
    pub kind: EndpointKind,
    /// Hostname or IP address.
    pub host: String,
    /// SSH port.
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    /// Lower value = tried first.
    pub priority: i32,
}

fn default_ssh_port() -> u16 {
    22
}

/// Connection lifecycle (see docs/ARCHITECTURE.md §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConnectionState {
    /// Not connected.
    Idle,
    /// Trying endpoints.
    Probing,
    /// SSH handshake / auth in progress.
    Authenticating,
    /// Connected through `endpoint`.
    Connected {
        /// Endpoint in use.
        endpoint: Endpoint,
    },
    /// Keep-alives are being missed.
    Degraded,
    /// Lost; trying the next endpoint.
    Reconnecting,
    /// No endpoint reachable.
    Unreachable,
    /// The host key differs from the trusted one. Requires explicit re-trust.
    HostKeyMismatch {
        /// SHA256 fingerprint presented by the server.
        presented: String,
    },
    /// Credentials rejected.
    AuthFailed,
}

/// Streamed progress of a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobEvent {
    /// Percentage + message.
    Progress {
        /// 0-100.
        percent: u8,
        /// Human-readable step.
        message: String,
    },
    /// A raw output line (already redacted).
    Log {
        /// Output line.
        line: String,
    },
    /// Non-fatal warning shown to the user.
    Warn {
        /// Warning text.
        message: String,
    },
    /// Structured result emitted by a script (`::result:: {json}`).
    Result {
        /// Raw JSON text.
        json: String,
    },
    /// Terminal event.
    Finished {
        /// Whether the job succeeded.
        ok: bool,
    },
}

/// Categories of errors surfaced to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// No endpoint reachable.
    Unreachable,
    /// Wrong credentials.
    AuthFailed,
    /// Host key changed.
    HostKeyMismatch,
    /// Board/OS cannot do this.
    Unsupported,
    /// Remote command failed.
    CommandFailed,
    /// Operation timed out.
    Timeout,
    /// Invalid input from the user.
    InvalidInput,
    /// Anything else.
    Internal,
}

/// A user-presentable error: what happened plus how to fix it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    /// Category.
    pub kind: ErrorKind,
    /// Plain-language description.
    pub message: String,
    /// Suggested fix, if any.
    pub hint: Option<String>,
}

impl ErrorInfo {
    /// Convenience constructor.
    pub fn new(kind: ErrorKind, message: impl Into<String>, hint: Option<&str>) -> Self {
        Self { kind, message: message.into(), hint: hint.map(str::to_owned) }
    }
}

impl fmt::Display for ErrorInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(h) = &self.hint {
            write!(f, " ({h})")?;
        }
        Ok(())
    }
}

// ───────────────────────── IPC payloads (UI ⇄ backend) ─────────────────────────

/// Basic information about the running app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    /// App version (SemVer).
    pub version: String,
    /// Operating system the app runs on (`windows`, `macos`, `linux`, `android`, `ios`).
    pub platform: String,
    /// CPU architecture of the client.
    pub arch: String,
}

/// One capability and its support level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilitySupport {
    /// Capability.
    pub capability: Capability,
    /// Support level.
    pub support: Support,
}

/// Board as shown in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSummary {
    /// Board id, e.g. `pi-zero-2-w`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Supported architectures.
    pub arch: Vec<Arch>,
    /// RAM variants (MiB).
    pub ram_mb: Vec<u32>,
    /// Capability matrix.
    pub capabilities: Vec<CapabilitySupport>,
    /// Verified on real hardware.
    pub verified: bool,
}

/// Compatibility verdict for a recipe on a board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatLevel {
    /// All requirements met.
    Compatible,
    /// Depends on the variant; the device will be probed.
    Uncertain,
    /// Not possible on this board.
    Incompatible,
}

/// Recipe as shown in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeSummary {
    /// Recipe id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Recipe version.
    pub version: String,
    /// Category (`network`, `storage`, ...).
    pub category: String,
    /// One-line description.
    pub summary: String,
    /// Whether a reboot is needed afterwards.
    pub reboot_required: bool,
    /// Whether the change may drop the current connection (auto-rollback armed).
    pub high_connection_risk: bool,
    /// Compatibility with the selected board, if one was given.
    pub compat: Option<CompatLevel>,
    /// Human-readable reasons for `Uncertain` / `Incompatible`.
    pub reasons: Vec<String>,
}

/// Device as shown in the device list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSummary {
    /// Device id.
    pub id: DeviceId,
    /// User-chosen name.
    pub name: String,
    /// Resolved board id, if known.
    pub board_id: Option<String>,
    /// Board display name, if known.
    pub board_name: Option<String>,
    /// Pi hostname.
    pub hostname: String,
    /// OS description, e.g. `Debian 13 (trixie)`.
    pub os: Option<String>,
    /// Current connection state.
    pub state: ConnectionState,
    /// Known endpoints, best first.
    pub endpoints: Vec<Endpoint>,
    /// True for placeholder data shown before real device management lands (Phase 1).
    pub demo: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arch_from_uname() {
        assert_eq!(Arch::from_uname("aarch64\n"), Some(Arch::Aarch64));
        assert_eq!(Arch::from_uname("armv7l"), Some(Arch::Armv7));
        assert_eq!(Arch::from_uname("armv6l"), Some(Arch::Armv6));
        assert_eq!(Arch::from_uname("riscv64"), None);
    }

    #[test]
    fn capability_roundtrip() {
        for c in Capability::ALL {
            assert_eq!(c.as_str().parse::<Capability>().unwrap(), c);
            let json = serde_json::to_string(&c).unwrap();
            assert_eq!(json, format!("\"{}\"", c.as_str()));
        }
        assert!("teleport".parse::<Capability>().is_err());
    }

    #[test]
    fn endpoint_default_port() {
        let e: Endpoint = serde_json::from_str(r#"{"kind":"usb","host":"10.55.0.1","priority":10}"#).unwrap();
        assert_eq!(e.port, 22);
        assert_eq!(e.kind, EndpointKind::Usb);
    }

    #[test]
    fn job_event_tagging() {
        let ev = JobEvent::Progress { percent: 40, message: "Installing".into() };
        let json = serde_json::to_string(&ev).unwrap();
        assert_eq!(json, r#"{"type":"progress","percent":40,"message":"Installing"}"#);
    }
}
