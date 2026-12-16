//! PiNAS recipes: versioned, idempotent automation bundles.
//!
//! See `docs/RECIPES.md` for the specification. This crate handles the
//! *client-side* part: parsing and validating manifests, checking board
//! compatibility, rendering placeholders, and parsing script output. Execution
//! (snapshot / watchdog / apply / verify / rollback) lives in `pinas-core`.

mod builtin;
mod manifest;
mod output;
mod placeholder;

pub use builtin::{Recipe, builtin};
pub use manifest::*;
pub use output::parse_output_line;
pub use placeholder::{PlaceholderError, render};

use pinas_boards::Board;
use pinas_protocol::Support;

/// Result of checking a recipe against a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compatibility {
    /// Every requirement is met.
    Compatible,
    /// Requirements depend on the variant / carrier board; probe the device.
    Uncertain(Vec<String>),
    /// At least one requirement is definitely not met.
    Incompatible(Vec<String>),
}

impl Compatibility {
    /// True unless definitely incompatible.
    pub fn is_offerable(&self) -> bool {
        !matches!(self, Compatibility::Incompatible(_))
    }
}

/// Check whether `manifest` can run on `board` (static check; the device's actual
/// arch and OS are verified again at plan time).
pub fn check_board(manifest: &Manifest, board: &Board) -> Compatibility {
    let mut hard = Vec::new();
    let mut soft = Vec::new();
    for cap in &manifest.requires.capabilities {
        match board.supports(*cap) {
            Support::Yes => {}
            Support::No => hard.push(format!("{} does not support `{cap}`", board.name)),
            Support::Depends => soft.push(format!("`{cap}` on {} depends on the variant", board.name)),
        }
    }
    if let Some(arches) = &manifest.requires.arch
        && !arches.iter().any(|a| board.can_run(*a))
    {
        let wanted: Vec<_> = arches.iter().map(|a| a.as_str()).collect();
        hard.push(format!("{} cannot run {}", board.name, wanted.join("/")));
    }
    if !hard.is_empty() {
        Compatibility::Incompatible(hard)
    } else if !soft.is_empty() {
        Compatibility::Uncertain(soft)
    } else {
        Compatibility::Compatible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinas_boards::BoardDb;

    fn recipe(id: &str) -> &'static Recipe {
        builtin().iter().find(|r| r.manifest.recipe.id == id).unwrap()
    }

    #[test]
    fn all_builtin_recipes_validate() {
        assert!(!builtin().is_empty());
        for r in builtin() {
            let issues = r.validate();
            assert!(issues.is_empty(), "{}: {issues:?}", r.manifest.recipe.id);
        }
    }

    #[test]
    fn usb_gadget_compat() {
        let db = BoardDb::builtin();
        let m = &recipe("usb-gadget-ethernet").manifest;
        assert_eq!(check_board(m, db.get("pi-zero-2-w").unwrap()), Compatibility::Compatible);
        assert!(matches!(check_board(m, db.get("pi-3-b").unwrap()), Compatibility::Incompatible(_)));
        assert!(matches!(check_board(m, db.get("cm4").unwrap()), Compatibility::Uncertain(_)));
    }

    #[test]
    fn hotspot_needs_wifi() {
        let db = BoardDb::builtin();
        let m = &recipe("wifi-access-point").manifest;
        assert_eq!(check_board(m, db.get("pi-5").unwrap()), Compatibility::Compatible);
        assert!(!check_board(m, db.get("pi-zero").unwrap()).is_offerable());
    }

    #[test]
    fn zeroclaw_not_on_armv6() {
        let db = BoardDb::builtin();
        let m = &recipe("zeroclaw-install").manifest;
        assert!(!check_board(m, db.get("pi-zero-w").unwrap()).is_offerable());
        assert_eq!(check_board(m, db.get("pi-zero-2-w").unwrap()), Compatibility::Compatible);
    }
}
