//! Raspberry Pi board capability database.
//!
//! The database is embedded from `data/boards.toml`. Boards are identified from
//! `/proc/device-tree/model` (see [`normalize_model`]).

use pinas_protocol::{Arch, Capability, Support};
use serde::Deserialize;
use std::sync::OnceLock;

const BUILTIN_TOML: &str = include_str!("../data/boards.toml");

/// Errors while loading a board database.
#[derive(Debug, thiserror::Error)]
pub enum BoardDbError {
    /// TOML could not be parsed.
    #[error("invalid board database: {0}")]
    Parse(#[from] toml::de::Error),
    /// Two boards share an id.
    #[error("duplicate board id `{0}`")]
    DuplicateId(String),
    /// Two boards claim the same model string.
    #[error("model string `{0}` is claimed by more than one board")]
    DuplicateModel(String),
}

/// One board family and its capabilities.
#[derive(Debug, Clone, Deserialize)]
pub struct Board {
    /// Stable id, e.g. `pi-zero-2-w`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Normalized `/proc/device-tree/model` strings that identify this board.
    pub models: Vec<String>,
    /// Architectures the board can run (actual arch depends on the installed OS).
    pub arch: Vec<Arch>,
    /// RAM variants in MiB.
    pub ram_mb: Vec<u32>,
    /// USB gadget (cable networking) support.
    pub usb_gadget: Support,
    /// On-board Wi-Fi.
    pub wifi: Support,
    /// Wi-Fi client + hotspot concurrently.
    pub wifi_concurrent_ap: Support,
    /// Wired Ethernet.
    pub ethernet: Support,
    /// NVMe storage.
    pub nvme: Support,
    /// Validated on real hardware by the project.
    #[serde(default)]
    pub verified: bool,
}

impl Board {
    /// Support level for a capability.
    pub fn supports(&self, cap: Capability) -> Support {
        match cap {
            Capability::UsbGadget => self.usb_gadget,
            Capability::Wifi => self.wifi,
            Capability::WifiConcurrentAp => self.wifi_concurrent_ap,
            Capability::Ethernet => self.ethernet,
            Capability::Nvme => self.nvme,
        }
    }

    /// Whether the board can run binaries for `arch`.
    pub fn can_run(&self, arch: Arch) -> bool {
        self.arch.contains(&arch)
    }
}

#[derive(Deserialize)]
struct RawDb {
    board: Vec<Board>,
}

/// A collection of boards.
#[derive(Debug, Clone)]
pub struct BoardDb {
    boards: Vec<Board>,
}

impl BoardDb {
    /// The database embedded in this build.
    pub fn builtin() -> &'static BoardDb {
        static DB: OnceLock<BoardDb> = OnceLock::new();
        DB.get_or_init(|| BoardDb::parse(BUILTIN_TOML).expect("embedded boards.toml is valid"))
    }

    /// Parse and validate a database from TOML text.
    pub fn parse(text: &str) -> Result<Self, BoardDbError> {
        let raw: RawDb = toml::from_str(text)?;
        let mut ids = std::collections::HashSet::new();
        let mut models = std::collections::HashSet::new();
        for b in &raw.board {
            if !ids.insert(b.id.as_str()) {
                return Err(BoardDbError::DuplicateId(b.id.clone()));
            }
            for m in &b.models {
                if !models.insert(m.as_str()) {
                    return Err(BoardDbError::DuplicateModel(m.clone()));
                }
            }
        }
        Ok(Self { boards: raw.board })
    }

    /// All boards.
    pub fn all(&self) -> &[Board] {
        &self.boards
    }

    /// Look up by id.
    pub fn get(&self, id: &str) -> Option<&Board> {
        self.boards.iter().find(|b| b.id == id)
    }

    /// Identify a board from a raw `/proc/device-tree/model` value.
    pub fn identify(&self, raw_model: &str) -> Option<&Board> {
        let model = normalize_model(raw_model);
        self.boards.iter().find(|b| b.models.contains(&model))
    }
}

/// Normalize a `/proc/device-tree/model` string: drop NUL bytes and the trailing
/// `Rev x.y` suffix, and trim whitespace.
///
/// `"Raspberry Pi Zero 2 W Rev 1.0\0"` → `"Raspberry Pi Zero 2 W"`
pub fn normalize_model(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|c| *c != '\0').collect();
    let cleaned = cleaned.trim();
    match cleaned.find(" Rev ") {
        Some(idx) => cleaned[..idx].trim_end().to_owned(),
        None => cleaned.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_parses() {
        assert!(BoardDb::builtin().all().len() >= 10);
    }

    #[test]
    fn identifies_reference_board() {
        let b = BoardDb::builtin().identify("Raspberry Pi Zero 2 W Rev 1.0\0").expect("zero 2 w");
        assert_eq!(b.id, "pi-zero-2-w");
        assert!(b.verified);
        assert_eq!(b.supports(Capability::UsbGadget), Support::Yes);
        assert_eq!(b.supports(Capability::WifiConcurrentAp), Support::Yes);
        assert!(b.can_run(Arch::Aarch64));
    }

    #[test]
    fn distinguishes_zero_variants() {
        let db = BoardDb::builtin();
        assert_eq!(db.identify("Raspberry Pi Zero W Rev 1.1").unwrap().id, "pi-zero-w");
        assert_eq!(db.identify("Raspberry Pi Zero Rev 1.3").unwrap().id, "pi-zero");
        assert_eq!(db.identify("Raspberry Pi 3 Model B Plus Rev 1.3").unwrap().id, "pi-3-b");
        assert_eq!(db.identify("Raspberry Pi 5 Model B Rev 1.0").unwrap().id, "pi-5");
    }

    #[test]
    fn unknown_board() {
        assert!(BoardDb::builtin().identify("Orange Pi 5").is_none());
    }

    #[test]
    fn pi3b_has_no_gadget() {
        let b = BoardDb::builtin().get("pi-3-b").unwrap();
        assert_eq!(b.supports(Capability::UsbGadget), Support::No);
    }

    #[test]
    fn rejects_duplicates() {
        let dup = r#"
[[board]]
id = "x"
name = "X"
models = ["X"]
arch = ["aarch64"]
ram_mb = [1]
usb_gadget = "no"
wifi = "no"
wifi_concurrent_ap = "no"
ethernet = "no"
nvme = "no"

[[board]]
id = "x"
name = "Y"
models = ["Y"]
arch = ["aarch64"]
ram_mb = [1]
usb_gadget = "no"
wifi = "no"
wifi_concurrent_ap = "no"
ethernet = "no"
nvme = "no"
"#;
        assert!(matches!(BoardDb::parse(dup), Err(BoardDbError::DuplicateId(_))));
    }
}
