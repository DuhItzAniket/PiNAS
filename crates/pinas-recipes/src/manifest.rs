use pinas_protocol::{Arch, Capability, EndpointKind};
use serde::Deserialize;
use std::collections::BTreeMap;

/// A parsed `recipe.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Identity and UX metadata.
    pub recipe: RecipeMeta,
    /// Compatibility requirements.
    #[serde(default)]
    pub requires: Requires,
    /// User-facing parameters (rendered as a form).
    #[serde(default)]
    pub params: BTreeMap<String, ParamSpec>,
    /// What to back up before applying.
    #[serde(default)]
    pub snapshot: Snapshot,
    /// Lifecycle scripts.
    pub steps: Steps,
    /// Endpoints registered on the device after a successful run.
    #[serde(default)]
    pub endpoints: Vec<EndpointTemplate>,
}

impl Manifest {
    /// Parse a manifest from TOML text.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }
}

/// `[recipe]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeMeta {
    /// Kebab-case unique id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// SemVer `x.y.z`.
    pub version: String,
    /// UI grouping.
    pub category: Category,
    /// One-line description.
    pub summary: String,
    /// Whether a reboot is needed afterwards.
    pub reboot: Reboot,
    /// How likely the change is to cut the current connection.
    pub connection_risk: Risk,
}

/// Recipe category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// Networking.
    Network,
    /// Disks and shares.
    Storage,
    /// General system configuration.
    System,
    /// AI agent.
    Agent,
    /// Hardening.
    Security,
}

/// Reboot requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reboot {
    /// No reboot.
    None,
    /// Suggested.
    Recommended,
    /// Changes take effect only after reboot.
    Required,
}

/// Connection risk; `High` arms the on-Pi rollback watchdog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Cannot affect connectivity.
    None,
    /// Unlikely to affect the current connection.
    Low,
    /// May drop the current connection.
    High,
}

/// `[requires]` table.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requires {
    /// Board capabilities that must be present.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Allowed architectures (`None` = any).
    pub arch: Option<Vec<Arch>>,
    /// Required network stack, e.g. `networkmanager`.
    pub network_stack: Option<String>,
    /// Minimum Debian major version (12 = bookworm, 13 = trixie).
    pub min_debian: Option<u32>,
}

/// Parameter types (drive form widgets and validation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    /// Free text.
    String,
    /// Masked, never logged, never has a default.
    Secret,
    /// Toggle.
    Bool,
    /// Integer.
    Int,
    /// One of `options`.
    Enum,
    /// IPv4 address with prefix, e.g. `10.55.0.1/24`.
    Ipv4Cidr,
}

/// One `[params.<name>]` entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamSpec {
    /// Widget / validation type.
    #[serde(rename = "type")]
    pub kind: ParamType,
    /// Form label.
    pub label: String,
    /// Default value (may contain placeholders).
    pub default: Option<toml::Value>,
    /// Minimum string length.
    pub min_len: Option<usize>,
    /// Maximum string length.
    pub max_len: Option<usize>,
    /// Allowed values for `enum`.
    pub options: Option<Vec<String>>,
}

impl ParamSpec {
    /// Resolve the default value (if any) to a plain string, substituting `{hostname}`.
    pub fn default_string(&self, hostname: &str) -> Option<String> {
        self.default.as_ref().map(|v| match v {
            toml::Value::String(s) => {
                crate::placeholder::render(s, hostname, &BTreeMap::new()).unwrap_or_else(|_| s.clone())
            }
            toml::Value::Boolean(b) => b.to_string(),
            toml::Value::Integer(i) => i.to_string(),
            other => other.to_string(),
        })
    }
}

/// `[snapshot]` table.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// Files/directories to archive.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Also export NetworkManager connection profiles.
    #[serde(default)]
    pub nm_connections: bool,
}

impl Snapshot {
    /// True if nothing would be backed up.
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && !self.nm_connections
    }
}

/// `[steps]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Steps {
    /// Already applied?
    pub check: Step,
    /// Make the change.
    pub apply: Step,
    /// Did it work?
    pub verify: Step,
    /// Undo.
    pub rollback: Step,
}

impl Steps {
    /// Iterate `(name, step)` pairs in lifecycle order.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &Step)> {
        [
            ("check", &self.check),
            ("apply", &self.apply),
            ("verify", &self.verify),
            ("rollback", &self.rollback),
        ]
        .into_iter()
    }
}

/// A single lifecycle script.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Path relative to the recipe directory.
    pub script: String,
    /// Execution identity.
    pub run_as: RunAs,
    /// Timeout (default chosen by the engine).
    pub timeout_secs: Option<u64>,
}

/// Who runs a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunAs {
    /// Via `sudo`.
    Root,
    /// As the SSH login user.
    User,
}

/// `[[endpoints]]` entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointTemplate {
    /// Link kind.
    pub kind: EndpointKind,
    /// Host template, e.g. `{param.address_ip}`.
    pub host: String,
    /// SSH port.
    #[serde(default = "default_port")]
    pub port: u16,
    /// Lower = preferred.
    pub priority: i32,
}

fn default_port() -> u16 {
    22
}

pub(crate) fn is_kebab(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub(crate) fn is_snake(s: &str) -> bool {
    !s.is_empty()
        && s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub(crate) fn is_semver(s: &str) -> bool {
    let parts: Vec<_> = s.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.parse::<u64>().is_ok())
}

/// Parse `a.b.c.d/n`.
pub fn parse_ipv4_cidr(s: &str) -> Option<(std::net::Ipv4Addr, u8)> {
    let (ip, prefix) = s.split_once('/')?;
    let prefix: u8 = prefix.parse().ok()?;
    (prefix <= 32).then_some(())?;
    Some((ip.parse().ok()?, prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert!(is_kebab("wifi-access-point"));
        assert!(!is_kebab("Wifi_AP"));
        assert!(is_snake("share_internet"));
        assert!(!is_snake("Share"));
        assert!(is_semver("1.0.0"));
        assert!(!is_semver("1.0"));
        assert_eq!(parse_ipv4_cidr("10.55.0.1/24").unwrap().1, 24);
        assert!(parse_ipv4_cidr("10.55.0.1/33").is_none());
        assert!(parse_ipv4_cidr("10.55.0/24").is_none());
    }
}
