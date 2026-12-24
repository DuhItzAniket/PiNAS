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
    /// SSH login username.
    #[serde(default)]
    pub username: String,
    /// RFC3339 timestamp of the last successful contact.
    #[serde(default)]
    pub last_seen: Option<String>,
    /// Trusted SHA256 host key fingerprint.
    #[serde(default)]
    pub host_key: Option<String>,
    /// Whether a sudo password is saved in the secret vault.
    #[serde(default)]
    pub sudo_saved: bool,
}

/// How PiNAS authenticates to a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    /// Per-device ed25519 SSH key stored in the vault.
    Key,
    /// Password authentication.
    Password,
}

/// Result of probing an SSH host's identity key (TOFU).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeHostResult {
    /// Hostname or IP that was probed.
    pub host: String,
    /// SSH port.
    pub port: u16,
    /// Key algorithm (e.g. `ssh-ed25519`).
    pub algorithm: String,
    /// SHA256 fingerprint (e.g. `SHA256:...`).
    pub sha256: String,
}

/// A network interface reported by device inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetInterface {
    /// Interface name (e.g. `wlan0`, `usb0`, `uap0`).
    pub name: String,
    /// Primary IPv4 address if assigned.
    pub ipv4: Option<String>,
    /// Link/operational state (e.g. `UP`, `DOWN`).
    pub state: String,
}

/// Hardware and OS inventory collected from a Pi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceInventory {
    /// Raw `/proc/device-tree/model` string.
    pub model: Option<String>,
    /// Matched board id from `pinas-boards`, if known.
    pub board_id: Option<String>,
    /// Reported hostname.
    pub hostname: String,
    /// Pretty OS name (e.g. `Debian GNU/Linux 13 (trixie)`).
    pub os_pretty: Option<String>,
    /// Debian major version if Debian-based (e.g. `13`).
    pub debian_version: Option<u32>,
    /// Kernel release (`uname -r`).
    pub kernel: String,
    /// CPU architecture.
    pub arch: Option<Arch>,
    /// Total RAM in MiB.
    pub ram_total_mb: u64,
    /// Root filesystem total size in GiB.
    pub disk_root_total_gb: f64,
    /// Root filesystem available size in GiB.
    pub disk_root_avail_gb: f64,
    /// Network interfaces.
    pub interfaces: Vec<NetInterface>,
}

/// A candidate Pi found during discovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredCandidate {
    /// Hostname or IP address.
    pub host: String,
    /// SSH port (default 22).
    pub port: u16,
    /// Link kind (`usb`, `lan`, `ap`, `remote`).
    pub kind: EndpointKind,
    /// How it was discovered (`usb_gadget`, `mdns`, `hostname`, `ap`, `sweep`).
    pub source: String,
    /// Advertised or resolved name, if any.
    pub name: Option<String>,
    /// Whether TCP port 22 responded.
    pub reachable: bool,
}

/// Request from the onboarding wizard (or CLI) to add a device.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddDeviceRequest {
    /// Display name chosen by the user.
    pub name: String,
    /// Board id chosen in the wizard, if any (refined by live inventory).
    pub board_id: Option<String>,
    /// Hostname or IP address.
    pub host: String,
    /// SSH port.
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    /// Endpoint kind.
    pub endpoint_kind: EndpointKind,
    /// SSH username.
    pub username: String,
    /// Login password for initial onboarding (not logged).
    pub password: Option<String>,
    /// Whether to save the password in the OS keychain for `sudo`.
    pub save_sudo_password: bool,
    /// Trusted host-key SHA256 fingerprint confirmed by the user (TOFU).
    pub expected_host_key: Option<String>,
}

impl fmt::Debug for AddDeviceRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AddDeviceRequest")
            .field("name", &self.name)
            .field("board_id", &self.board_id)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("endpoint_kind", &self.endpoint_kind)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .field("save_sudo_password", &self.save_sudo_password)
            .field("expected_host_key", &self.expected_host_key)
            .finish()
    }
}

/// Output of a remote command execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecOutput {
    /// Process exit status.
    pub exit_code: i32,
    /// Standard output (redacted).
    pub stdout: String,
    /// Standard error (redacted).
    pub stderr: String,
}

/// One entry in the local audit log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Auto-incrementing row id.
    pub id: i64,
    /// Associated device, if any.
    pub device_id: Option<DeviceId>,
    /// Short action identifier (e.g. `onboard`, `exec`, `exec_sudo`, `connect`).
    pub action: String,
    /// Redacted command or description.
    pub command: String,
    /// Exit status if applicable.
    pub exit_code: Option<i32>,
    /// RFC3339 timestamp.
    pub created_at: String,
}

/// Streamed event emitted from an active PTY terminal session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TerminalEvent {
    /// UTF-8 (lossy) output chunk from the remote shell.
    Data {
        /// Terminal session id.
        session_id: String,
        /// Terminal output bytes (UTF-8).
        data: String,
    },
    /// Remote shell closed.
    Closed {
        /// Terminal session id.
        session_id: String,
        /// Exit code if reported.
        exit_code: Option<i32>,
    },
}

// ───────────────────────── Pluggable AI Agent types (ADR-0004) ─────────────────────────

/// Transport protocol used to talk to a user-selected AI agent backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTransportKind {
    /// JSON-RPC 2.0 (ACP) over an SSH exec channel's stdin/stdout (zero open ports).
    AcpStdio,
    /// OpenAI-compatible HTTP chat API (e.g. Ollama, llama.cpp, vLLM, OpenRouter).
    OpenAiHttp,
    /// Any interactive CLI launched inside PiNAS's SSH PTY terminal.
    InteractiveCli,
}

/// Built-in AI agent backend preset surfaced in the agent selector UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPreset {
    /// Stable preset identifier (e.g. `zeroclaw`, `ollama`, `generic-acp`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Short description of how it runs and when to pick it.
    pub summary: String,
    /// Transport used to connect.
    pub transport: AgentTransportKind,
    /// Default command launched on the Pi for `acp_stdio` / `interactive_cli`.
    pub default_command: Option<String>,
    /// Default HTTP base URL for `openai_http`.
    pub default_endpoint: Option<String>,
    /// Optional built-in install recipe id (e.g. `zeroclaw-install`).
    pub install_recipe: Option<String>,
    /// Recommended minimum RAM on the Pi in MiB.
    pub min_ram_mb: u32,
    /// Plain-language hardware recommendation.
    pub recommended_for: String,
}

/// User-configured AI agent profile attached to a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    /// Profile identifier.
    pub id: String,
    /// Owning device id.
    #[serde(default)]
    pub device_id: Option<DeviceId>,
    /// Base preset id (`zeroclaw`, `generic-acp`, `ollama`, `openai-compatible`, `custom-cli`).
    pub preset_id: String,
    /// Display name chosen by the user.
    pub name: String,
    /// Transport used to connect.
    pub transport: AgentTransportKind,
    /// Command executed over SSH (for `acp_stdio` / `interactive_cli`).
    pub command: Option<String>,
    /// HTTP base URL (for `openai_http`).
    pub endpoint: Option<String>,
    /// Optional default model identifier.
    pub model: Option<String>,
    /// Whether HTTP requests are tunnelled through SSH `direct-tcpip` (zero open ports on Pi).
    #[serde(default)]
    pub via_ssh_tunnel: bool,
    /// True when an API key is saved in the OS secret vault (never exposed here).
    #[serde(default)]
    pub api_key_stored: bool,
    /// True if this is the default profile for the device.
    #[serde(default)]
    pub is_default: bool,
}

/// Request to create or update a per-device AI agent profile.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveAgentProfileRequest {
    /// Existing profile id to update, or `None` to create a new profile.
    pub id: Option<String>,
    /// Owning device id.
    pub device_id: DeviceId,
    /// Base preset id.
    pub preset_id: String,
    /// Display name.
    pub name: String,
    /// Transport kind.
    pub transport: AgentTransportKind,
    /// Command for `acp_stdio` / `interactive_cli`.
    pub command: Option<String>,
    /// HTTP base URL for `openai_http`.
    pub endpoint: Option<String>,
    /// Optional default model name.
    pub model: Option<String>,
    /// Tunnel HTTP through SSH `direct-tcpip`.
    pub via_ssh_tunnel: bool,
    /// Optional API key to save in the OS secret vault (never logged or stored in SQLite).
    pub api_key: Option<String>,
    /// Mark as the device's default agent.
    pub is_default: bool,
}

impl fmt::Debug for SaveAgentProfileRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaveAgentProfileRequest")
            .field("id", &self.id)
            .field("device_id", &self.device_id)
            .field("preset_id", &self.preset_id)
            .field("name", &self.name)
            .field("transport", &self.transport)
            .field("command", &self.command)
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("via_ssh_tunnel", &self.via_ssh_tunnel)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("is_default", &self.is_default)
            .finish()
    }
}

/// Result of probing an agent profile's connectivity and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProbeResult {
    /// True if the backend responded cleanly.
    pub ok: bool,
    /// Reported agent/server name (e.g. `zeroclaw-acp`).
    pub agent_name: Option<String>,
    /// Reported agent/server version (e.g. `0.9.1`).
    pub agent_version: Option<String>,
    /// Transport probed.
    pub transport: AgentTransportKind,
    /// Plain-language details or available models.
    pub details: String,
}

/// One message in a unified agent chat conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChatMessage {
    /// Role (`user`, `assistant`, or `system`).
    pub role: String,
    /// Plain text / markdown message body.
    pub content: String,
}

/// Request to send a chat turn to an agent profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChatRequest {
    /// Target profile id.
    pub profile_id: String,
    /// Optional existing ACP session id to continue.
    pub session_id: Option<String>,
    /// Conversation history ending with the latest user message.
    pub messages: Vec<AgentChatMessage>,
}

/// Response from one agent chat turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChatReply {
    /// ACP or conversation session identifier.
    pub session_id: String,
    /// Complete assistant reply text (redacted).
    pub reply: String,
    /// Streamed chunks received during generation (if any).
    pub chunks: Vec<String>,
    /// Optional tool/status notes reported by the agent.
    pub tool_notes: Vec<String>,
}

// ───────────────────────── Phase 2: Control types ─────────────────────────

/// Decoded Raspberry Pi firmware throttling flags from `vcgencmd get_throttled`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThrottleFlags {
    /// Bit 0: under-voltage detected right now.
    pub under_voltage_now: bool,
    /// Bit 1: ARM frequency capped right now.
    pub arm_freq_capped_now: bool,
    /// Bit 2: currently throttled.
    pub throttled_now: bool,
    /// Bit 3: soft temperature limit active right now.
    pub soft_temp_limit_now: bool,
    /// Bit 16: under-voltage occurred since boot.
    pub under_voltage_occurred: bool,
    /// Bit 17: ARM frequency capping occurred since boot.
    pub arm_freq_capped_occurred: bool,
    /// Bit 18: throttling occurred since boot.
    pub throttled_occurred: bool,
    /// Bit 19: soft temperature limit occurred since boot.
    pub soft_temp_limit_occurred: bool,
    /// Plain-language warnings derived from active and historical flags.
    pub warnings: Vec<String>,
}

/// Usage summary for one mounted filesystem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskUsage {
    /// Mount point (e.g. `/`, `/boot/firmware`).
    pub mount: String,
    /// Source device or filesystem name.
    pub filesystem: String,
    /// Used space in GiB.
    pub used_gb: f64,
    /// Total space in GiB.
    pub total_gb: f64,
    /// Used percentage (0–100).
    pub used_pct: u8,
}

/// Live system telemetry sample collected from a Pi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    /// CPU utilization percentage (0.0–100.0).
    pub cpu_pct: f32,
    /// 1-minute load average.
    pub load_1m: f32,
    /// 5-minute load average.
    pub load_5m: f32,
    /// 15-minute load average.
    pub load_15m: f32,
    /// SoC temperature in Celsius, if exposed by thermal sysfs.
    pub temp_c: Option<f32>,
    /// Raw bitmask from `vcgencmd get_throttled`, if available.
    pub throttled_raw: Option<u32>,
    /// Decoded firmware throttle flags and plain-language warnings.
    pub throttle_flags: ThrottleFlags,
    /// Used RAM in MiB (`MemTotal - MemAvailable`).
    pub ram_used_mb: u64,
    /// Total RAM in MiB.
    pub ram_total_mb: u64,
    /// Used swap in MiB.
    pub swap_used_mb: u64,
    /// Total swap in MiB.
    pub swap_total_mb: u64,
    /// System uptime in seconds.
    pub uptime_secs: u64,
    /// Mounted real filesystems.
    pub disks: Vec<DiskUsage>,
    /// Cumulative received bytes across non-loopback interfaces.
    pub net_rx_bytes: u64,
    /// Cumulative transmitted bytes across non-loopback interfaces.
    pub net_tx_bytes: u64,
    /// Sample timestamp (RFC3339).
    pub sampled_at: String,
}

/// One systemd service unit row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceInfo {
    /// Unit name (e.g. `ssh.service`, `NetworkManager.service`).
    pub unit: String,
    /// Load state (`loaded`, `not-found`, `masked`, ...).
    pub load_state: String,
    /// Active state (`active`, `inactive`, `failed`, ...).
    pub active_state: String,
    /// Sub state (`running`, `exited`, `dead`, ...).
    pub sub_state: String,
    /// Human-readable unit description.
    pub description: String,
}

/// Action to run on a systemd service unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAction {
    /// Start the unit now.
    Start,
    /// Stop the unit now.
    Stop,
    /// Restart the unit now.
    Restart,
    /// Enable the unit at boot.
    Enable,
    /// Disable the unit at boot.
    Disable,
}

impl ServiceAction {
    /// Canonical `systemctl` verb.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Enable => "enable",
            Self::Disable => "disable",
        }
    }
}

/// Summary of an `apt` package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageSummary {
    /// Debian package name.
    pub name: String,
    /// Installed version, if installed.
    pub version: Option<String>,
    /// One-line package summary.
    pub summary: String,
    /// Whether currently installed on the Pi.
    pub installed: bool,
}

/// Curated recommended app offered in the Packages tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecommendedApp {
    /// Short catalog id.
    pub id: String,
    /// Debian package name to install.
    pub package: String,
    /// Friendly display name.
    pub name: String,
    /// One-line description.
    pub summary: String,
    /// Category label (`Monitoring`, `Utilities`, `NAS`, `Security`).
    pub category: String,
}

/// One file or directory returned by SFTP directory listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Base filename.
    pub name: String,
    /// Normalized absolute POSIX path.
    pub path: String,
    /// True for directories.
    pub is_dir: bool,
    /// Size in bytes.
    pub size: u64,
    /// POSIX mode bits if reported.
    pub permissions: Option<u32>,
    /// Modification Unix timestamp (seconds) if reported.
    pub modified: Option<u64>,
}

/// Parameters for querying `journalctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogQuery {
    /// Optional systemd unit filter (e.g. `NetworkManager.service`).
    pub unit: Option<String>,
    /// Optional syslog priority (`emerg`..`debug`).
    pub priority: Option<String>,
    /// Optional time window (`boot`, `15 min ago`, `1 hour ago`, `today`, ...).
    pub since: Option<String>,
    /// Maximum lines to return (clamped server-side).
    pub lines: u32,
}

/// Structured hardware/boot toggle parsed from `config.txt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootToggle {
    /// Stable toggle key (e.g. `i2c`, `spi`, `uart`, `audio`, `camera`, `arm_boost`, `usb_gadget`).
    pub key: String,
    /// Friendly label.
    pub label: String,
    /// Short explanation.
    pub description: String,
    /// Whether currently enabled in `config.txt`.
    pub enabled: bool,
}

/// Raspberry Pi boot configuration (`config.txt`) and its saved backups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootConfig {
    /// Active file path on the Pi (`/boot/firmware/config.txt` or `/boot/config.txt`).
    pub path: String,
    /// Full raw file contents.
    pub raw: String,
    /// Parsed structured toggles.
    pub toggles: Vec<BootToggle>,
    /// Available backup filenames under `/var/lib/pinas/backups/`.
    pub backups: Vec<String>,
}

/// Core OS settings displayed in the System tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemSettings {
    /// Current hostname.
    pub hostname: String,
    /// Current IANA timezone (e.g. `Asia/Kolkata`).
    pub timezone: String,
    /// Current Wi-Fi regulatory domain ISO country code, if set (e.g. `IN`).
    pub wifi_country: Option<String>,
}

/// Power action executed on a Pi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    /// Reboot the board.
    Reboot,
    /// Shut down the board safely.
    Shutdown,
}

// ───────────────────────── Phase 3: Recipes & Network types ─────────────────────────

/// Parameter input widget type for a recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeParamType {
    /// Free text string.
    String,
    /// Secret value (masked in UI, never logged, passed via `0600` env file).
    Secret,
    /// Boolean toggle.
    Bool,
    /// Integer number.
    Int,
    /// One value from `options`.
    Enum,
    /// IPv4 address with prefix (`a.b.c.d/n`).
    Ipv4Cidr,
}

/// UI metadata for one recipe parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeParamSpec {
    /// Parameter key (snake_case).
    pub name: String,
    /// Widget/validation type.
    pub kind: RecipeParamType,
    /// Friendly label.
    pub label: String,
    /// Resolved default value as a string, if any.
    pub default: Option<String>,
    /// Minimum string length.
    pub min_len: Option<usize>,
    /// Maximum string length.
    pub max_len: Option<usize>,
    /// Allowed choices for `enum`.
    pub options: Vec<String>,
}

/// Full recipe details used by the Recipes tab form & preview drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeDetail {
    /// Summary fields and compatibility verdict.
    pub summary: RecipeSummary,
    /// Declared parameters (in alphabetical order).
    pub params: Vec<RecipeParamSpec>,
    /// Paths backed up before applying.
    pub snapshot_paths: Vec<String>,
    /// Whether NetworkManager connection profiles are backed up.
    pub snapshots_nm: bool,
    /// Whether `connection_risk = high` arms the auto-rollback watchdog.
    pub watchdog_armed: bool,
}

/// Outcome of running a recipe's `check.sh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeCheckState {
    /// Exit code `0`: already configured.
    Applied,
    /// Exit code `1`: not configured yet.
    NotApplied,
    /// Exit code `2`: not applicable on this device.
    NotApplicable,
}

/// Result of checking whether a recipe is currently applied on a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeCheckResult {
    /// Recipe id.
    pub recipe_id: String,
    /// Parsed check state.
    pub state: RecipeCheckState,
    /// Message printed by `check.sh`.
    pub message: String,
}

/// Action requested for a recipe run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeAction {
    /// Snapshot (optional watchdog) → apply → verify → commit (auto-rollback on failure).
    Apply,
    /// Undo the recipe via `rollback.sh`.
    Rollback,
}

/// Request to apply or roll back a recipe on a device.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeRunRequest {
    /// Recipe id.
    pub recipe_id: String,
    /// Action to perform.
    pub action: RecipeAction,
    /// Parameter values keyed by parameter name.
    pub params: std::collections::BTreeMap<String, String>,
}

impl fmt::Debug for RecipeRunRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecipeRunRequest")
            .field("recipe_id", &self.recipe_id)
            .field("action", &self.action)
            .field("param_keys", &self.params.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// Final result of executing a recipe on a device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeRunOutcome {
    /// Unique run identifier.
    pub run_id: String,
    /// Recipe id.
    pub recipe_id: String,
    /// Action executed.
    pub action: RecipeAction,
    /// True if apply+verify (or rollback) succeeded.
    pub ok: bool,
    /// True if automatic rollback ran after a failure.
    pub rolled_back: bool,
    /// Whether the recipe declares `reboot = required`.
    pub reboot_required: bool,
    /// Parsed, redacted event stream from script stdout.
    pub events: Vec<JobEvent>,
    /// Endpoints registered into the local device profile on commit.
    pub registered_endpoints: Vec<Endpoint>,
    /// Plain-language summary.
    pub summary: String,
}

/// One Wi-Fi network returned by `nmcli dev wifi list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiNetwork {
    /// Network SSID.
    pub ssid: String,
    /// Signal strength (0–100).
    pub signal: u8,
    /// Security label (e.g. `WPA2`, `WPA3`, `open`).
    pub security: String,
    /// Channel frequency (e.g. `2437 MHz`).
    pub freq: String,
    /// True if currently connected.
    pub in_use: bool,
}

/// One saved NetworkManager Wi-Fi connection profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiProfile {
    /// NetworkManager connection name.
    pub name: String,
    /// Bound interface, if any.
    pub device: Option<String>,
    /// Active connection flag.
    pub active: bool,
}

/// One client station associated with the Pi's hotspot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotspotClient {
    /// Client MAC address.
    pub mac: String,
    /// Signal strength in dBm, if reported.
    pub signal_dbm: Option<i32>,
    /// IPv4 address from DHCP leases, if readable.
    pub ip: Option<String>,
    /// Hostname from DHCP leases, if readable.
    pub hostname: Option<String>,
}

/// Live hotspot (AP) summary for the Network tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotspotInfo {
    /// Active AP interface (e.g. `uap0`).
    pub interface: String,
    /// NetworkManager connection name.
    pub connection_name: String,
    /// Broadcast SSID.
    pub ssid: String,
    /// Active channel, if known.
    pub channel: Option<u32>,
    /// IPv4 address assigned to the AP interface.
    pub ip: Option<String>,
    /// Currently connected clients.
    pub clients: Vec<HotspotClient>,
    /// Ready-to-render SVG QR code (`WIFI:T:WPA;S:...;;`) when SSID is known.
    pub qr_svg: Option<String>,
}

/// Snapshot of all networking paths for the Network tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkOverview {
    /// All network interfaces reported by `ip -br a`.
    pub interfaces: Vec<NetInterface>,
    /// Saved Wi-Fi client profiles.
    pub wifi_profiles: Vec<WifiProfile>,
    /// Active hotspot info, if enabled.
    pub hotspot: Option<HotspotInfo>,
    /// True if a USB gadget Ethernet interface (`usb0`/`usb1`) is up.
    pub usb_gadget_up: bool,
    /// IPv4 address on the active USB gadget interface, if any.
    pub usb_gadget_ip: Option<String>,
}

// ───────────────────────── Phase 5: NAS & Storage types ─────────────────────────

/// Partition entry reported by `lsblk`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionInfo {
    /// Short kernel name (e.g. `sda1`, `mmcblk0p2`).
    pub name: String,
    /// Full device path (e.g. `/dev/sda1`).
    pub path: String,
    /// Partition size in bytes.
    pub size_bytes: u64,
    /// Filesystem type (`ext4`, `exfat`, `vfat`, ...).
    pub fstype: Option<String>,
    /// Filesystem UUID.
    pub uuid: Option<String>,
    /// Filesystem label.
    pub label: Option<String>,
    /// Active mount point, if mounted.
    pub mountpoint: Option<String>,
    /// True for boot/root/swap system partitions (never offered for destructive actions).
    pub is_system: bool,
}

/// Physical block device discovered on the Pi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDevice {
    /// Short kernel name (e.g. `sda`, `nvme0n1`, `mmcblk0`).
    pub name: String,
    /// Full device path (e.g. `/dev/sda`).
    pub path: String,
    /// Drive model string, if reported.
    pub model: Option<String>,
    /// Drive serial number, if reported.
    pub serial: Option<String>,
    /// Transport (`usb`, `nvme`, `mmc`, `sata`, ...).
    pub transport: Option<String>,
    /// Total capacity in bytes.
    pub size_bytes: u64,
    /// True if removable media.
    pub removable: bool,
    /// True if this disk hosts `/`, `/boot`, `/boot/firmware`, `[SWAP]`, or `mmcblk0`.
    pub is_system_disk: bool,
    /// True if `smartctl` can likely inspect this device (`usb`, `sata`, `nvme`).
    pub smart_capable: bool,
    /// Child partitions.
    pub partitions: Vec<PartitionInfo>,
}

/// Filesystem format offered by the safe disk format wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatFilesystem {
    /// Linux native ext4 (recommended for Pi-only NAS drives).
    Ext4,
    /// exFAT (readable directly on Windows/macOS/Linux).
    Exfat,
}

/// Guarded destructive format request verified against live disk identity before running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatDiskRequest {
    /// Target whole-disk path (e.g. `/dev/sda`).
    pub device_path: String,
    /// Expected serial number (must match live `lsblk` when present).
    pub expected_serial: Option<String>,
    /// Expected exact size in bytes (must match live `lsblk`).
    pub expected_size_bytes: u64,
    /// Filesystem to create.
    pub filesystem: FormatFilesystem,
    /// Optional volume label.
    pub label: String,
    /// Typed confirmation matching the bare disk name (e.g. `sda`).
    pub confirm_device_name: String,
}

/// Request to mount a partition by UUID (optionally persisting via `/etc/fstab` with `nofail`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountRequest {
    /// Filesystem UUID.
    pub uuid: String,
    /// Target directory under `/mnt/`, `/srv/`, or `/media/`.
    pub mountpoint: String,
    /// Filesystem type (`auto`, `ext4`, `exfat`, ...).
    pub fstype: String,
    /// Optional owning username to `chown` the mounted directory.
    pub owner: Option<String>,
    /// Persist in `/etc/fstab` using `nofail,x-systemd.device-timeout=10`.
    pub persistent_fstab: bool,
}

/// Managed Samba share definition parsed from `/etc/samba/pinas.d/*.conf`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SambaShare {
    /// Share name (as seen in `\\host\<name>`).
    pub name: String,
    /// Local directory path exported on the Pi.
    pub path: String,
    /// Optional description.
    pub comment: String,
    /// Read-only flag.
    pub read_only: bool,
    /// Guest access flag.
    pub guest_ok: bool,
    /// macOS Time Machine (`vfs_fruit`) enabled.
    pub time_machine: bool,
    /// Allowed Samba usernames (if restricted).
    pub valid_users: Option<String>,
}

/// Drive SMART health summary from `smartctl -j -H -A`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartHealth {
    /// Queried block device path.
    pub device_path: String,
    /// True if `smartctl` returned valid SMART data.
    pub available: bool,
    /// Overall SMART self-assessment (`Some(true)` = PASSED).
    pub passed: Option<bool>,
    /// Drive temperature in Celsius, if reported.
    pub temperature_c: Option<i32>,
    /// Power-on hours, if reported.
    pub power_on_hours: Option<u64>,
    /// Human-readable status summary.
    pub summary: String,
    /// Optional USB bridge or missing-tool warning.
    pub warning: Option<String>,
}

/// Full Storage & NAS snapshot shown in the Storage tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageOverview {
    /// Physical block devices (excluding `loop` and `zram`).
    pub disks: Vec<BlockDevice>,
    /// Managed Samba shares.
    pub shares: Vec<SambaShare>,
    /// True if `smbd` is installed.
    pub samba_installed: bool,
    /// True if `smbd` service is active.
    pub samba_active: bool,
    /// True if `wsdd2` Windows discovery daemon is active.
    pub wsdd_active: bool,
    /// Active PiNAS-managed NFS export lines.
    pub nfs_exports: Vec<String>,
    /// Recommended hostname/IP for `\\<host>\<share>` / `smb://<host>/<share>`.
    pub smb_host_hint: String,
}

// ───────────────────────── Phase 6: Flash & provisioning types ─────────────────────────

/// Whether SD-card flashing is supported on the current host platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashSupportInfo {
    /// True on Windows, macOS, and Linux desktops; false on mobile.
    pub supported: bool,
    /// Host platform name (`windows`, `macos`, `linux`, `android`, `ios`).
    pub platform: String,
    /// Plain-language reason when unsupported.
    pub reason: Option<String>,
}

/// One official Raspberry Pi OS image entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsImageEntry {
    /// Stable catalog identifier.
    pub id: String,
    /// Display name (e.g. `Raspberry Pi OS Lite (64-bit)`).
    pub name: String,
    /// Short description.
    pub description: String,
    /// Direct download URL (`.img.xz` or `.img`).
    pub url: String,
    /// Uncompressed image size in bytes, if published.
    pub extract_size: Option<u64>,
    /// Expected SHA-256 hex digest of the uncompressed image, if published.
    pub extract_sha256: Option<String>,
    /// Download size in bytes, if published.
    pub download_size: Option<u64>,
    /// Release date string, if published.
    pub release_date: Option<String>,
    /// Provisioning format (`cloudinit-rpi`, `systemd`, etc.).
    pub init_format: Option<String>,
    /// Compatible Raspberry Pi Imager device tags.
    pub devices: Vec<String>,
    /// Highlighted recommendation for the selected board.
    pub recommended: bool,
}

/// One removable SD card or USB drive eligible for flashing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovableDisk {
    /// Short confirmation identifier (e.g. `disk2` or `sda`).
    pub id: String,
    /// Raw device path (e.g. `\\.\PhysicalDrive2`, `/dev/sda`, `/dev/rdisk2`).
    pub path: String,
    /// Friendly hardware model name.
    pub name: String,
    /// Total capacity in bytes.
    pub size_bytes: u64,
    /// Bus type (`USB`, `SD`, `mmc`, ...).
    pub bus: String,
    /// Any currently mounted drive letters / mount points.
    pub mountpoints: Vec<String>,
}

/// First-boot cloud-init pre-configuration options written to the FAT boot partition.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreconfigOptions {
    /// Initial hostname (e.g. `pinas`).
    pub hostname: String,
    /// Initial login username.
    pub username: String,
    /// Optional login password (redacted from Debug/logs).
    pub password: Option<String>,
    /// Optional SSH public key (if omitted, PiNAS can generate one during flashing).
    pub ssh_public_key: Option<String>,
    /// Optional Wi-Fi SSID to join on first boot.
    pub wifi_ssid: Option<String>,
    /// Optional Wi-Fi password (redacted from Debug/logs).
    pub wifi_password: Option<String>,
    /// 2-letter ISO Wi-Fi regulatory country code (e.g. `IN`, `US`).
    pub wifi_country: Option<String>,
    /// IANA timezone (e.g. `Asia/Kolkata`, `UTC`).
    pub timezone: String,
    /// Locale (e.g. `en_US.UTF-8`).
    pub locale: String,
    /// Enable `dtoverlay=dwc2,dr_mode=peripheral` in `config.txt` for USB cable networking.
    pub enable_usb_gadget: bool,
    /// Enable first-boot hotspot script note/config.
    pub enable_hotspot: bool,
    /// Optional hotspot SSID.
    pub hotspot_ssid: Option<String>,
    /// Optional hotspot password (redacted from Debug/logs).
    pub hotspot_password: Option<String>,
}

impl fmt::Debug for PreconfigOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreconfigOptions")
            .field("hostname", &self.hostname)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .field("ssh_public_key", &self.ssh_public_key.is_some())
            .field("wifi_ssid", &self.wifi_ssid)
            .field("wifi_password", &self.wifi_password.as_ref().map(|_| "[REDACTED]"))
            .field("wifi_country", &self.wifi_country)
            .field("timezone", &self.timezone)
            .field("locale", &self.locale)
            .field("enable_usb_gadget", &self.enable_usb_gadget)
            .field("enable_hotspot", &self.enable_hotspot)
            .field("hotspot_ssid", &self.hotspot_ssid)
            .field("hotspot_password", &self.hotspot_password.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

/// Generated cloud-init NoCloud files ready to preview or write to the boot partition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudInitBundle {
    /// `meta-data` YAML document.
    pub meta_data: String,
    /// `user-data` YAML document.
    pub user_data: String,
    /// Optional `network-config` Netplan v2 YAML document.
    pub network_config: Option<String>,
    /// Lines to append idempotently to `config.txt`.
    pub config_txt_append: Vec<String>,
    /// Newly generated SSH public key (OpenSSH format), if one was created.
    pub generated_public_key: Option<String>,
}

/// Guarded request to download, verify, and flash an OS image to a removable drive.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashWriteRequest {
    /// HTTPS image URL (`.img.xz` or `.img`).
    pub image_url: String,
    /// Expected uncompressed SHA-256 hex digest, if known.
    pub extract_sha256: Option<String>,
    /// Target removable disk path (`\\.\PhysicalDriveN`, `/dev/sdX`, ...).
    pub disk_path: String,
    /// Typed confirmation matching [`RemovableDisk::id`].
    pub confirm_disk_id: String,
    /// Optional pre-configuration options.
    pub preconfig: Option<PreconfigOptions>,
}

impl fmt::Debug for FlashWriteRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlashWriteRequest")
            .field("image_url", &self.image_url)
            .field("extract_sha256", &self.extract_sha256)
            .field("disk_path", &self.disk_path)
            .field("confirm_disk_id", &self.confirm_disk_id)
            .field("has_preconfig", &self.preconfig.is_some())
            .finish()
    }
}

/// Result of a flash or pre-configuration operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashWriteOutcome {
    /// True if the write & verification completed cleanly.
    pub ok: bool,
    /// Uncompressed bytes written.
    pub bytes_written: u64,
    /// True if SHA-256 matched the published digest.
    pub sha256_verified: bool,
    /// Files written to the boot partition.
    pub preconfig_written: Vec<String>,
    /// Boot directory path if mounted/written.
    pub boot_dir: Option<String>,
    /// Human-readable summary.
    pub summary: String,
}

// ───────────────────────── Phase 7: Mobile QR Pairing ─────────────────────────

/// Short-lived encrypted device pairing export shown as a QR code + 6-digit PIN.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingExport {
    /// Encrypted pairing token (`pinas-pair://v1/...`).
    pub token: String,
    /// 6-digit verification PIN required to decrypt `token`.
    pub pin: String,
    /// Ready-to-render SVG QR code encoding `token`.
    pub qr_svg: String,
    /// Remaining lifetime in seconds.
    pub expires_in_secs: u64,
    /// Friendly name of the exported device.
    pub device_name: String,
}

impl fmt::Debug for PairingExport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingExport")
            .field("token", &"[REDACTED]")
            .field("pin", &"[REDACTED]")
            .field("expires_in_secs", &self.expires_in_secs)
            .field("device_name", &self.device_name)
            .finish()
    }
}

/// Request to import a paired device from another PiNAS instance.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingImportRequest {
    /// Encrypted pairing token (`pinas-pair://v1/...`).
    pub token: String,
    /// 6-digit PIN displayed on the exporting device.
    pub pin: String,
}

impl fmt::Debug for PairingImportRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingImportRequest")
            .field("token", &"[REDACTED]")
            .field("pin", &"[REDACTED]")
            .finish()
    }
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
