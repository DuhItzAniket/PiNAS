//! PiNAS core.
//!
//! The only crate that composes adapters (see the dependency rules in
//! `docs/ARCHITECTURE.md` §5): device management, multi-endpoint `SessionPool`,
//! live inventory, secret redaction, and the embedded board/recipe catalog.

pub mod agents;
pub mod control;
pub mod flash_ops;
pub mod inventory;
pub mod manager;
pub mod network;
pub mod pairing;
pub mod recipe_engine;
pub mod redact;
pub mod session_pool;
pub mod storage;

pub use manager::PiNasCore;
pub use pinas_agent as agent;
pub use pinas_boards as boards;
pub use pinas_discovery as discovery;
pub use pinas_flash as flash;
pub use pinas_protocol as protocol;
pub use pinas_recipes as recipes;
pub use pinas_ssh as ssh;
pub use pinas_store as store;

use pinas_boards::{Board, BoardDb};
use pinas_protocol::{BoardSummary, CapabilitySupport, CompatLevel, RecipeSummary};
use pinas_recipes::{Compatibility, Reboot, Recipe, Risk};

/// Built-in boards and recipes.
#[derive(Debug, Clone, Copy)]
pub struct Catalog {
    boards: &'static BoardDb,
    recipes: &'static [Recipe],
}

impl Default for Catalog {
    fn default() -> Self {
        Self::builtin()
    }
}

impl Catalog {
    /// Catalog embedded in this build.
    pub fn builtin() -> Self {
        Self { boards: BoardDb::builtin(), recipes: pinas_recipes::builtin() }
    }

    /// Board database.
    pub fn boards(&self) -> &'static BoardDb {
        self.boards
    }

    /// All recipes.
    pub fn recipes(&self) -> &'static [Recipe] {
        self.recipes
    }

    /// Find a recipe by id.
    pub fn recipe(&self, id: &str) -> Option<&'static Recipe> {
        self.recipes.iter().find(|r| r.manifest.recipe.id == id)
    }

    /// Every recipe with its compatibility for `board`.
    pub fn recipes_for(&self, board: &Board) -> Vec<(&'static Recipe, Compatibility)> {
        self.recipes.iter().map(|r| (r, pinas_recipes::check_board(&r.manifest, board))).collect()
    }

    /// UI summaries of all boards.
    pub fn board_summaries(&self) -> Vec<BoardSummary> {
        self.boards.all().iter().map(board_summary).collect()
    }

    /// UI summaries of all recipes, with compatibility if `board` is given.
    pub fn recipe_summaries(&self, board: Option<&Board>) -> Vec<RecipeSummary> {
        self.recipes
            .iter()
            .map(|r| recipe_summary(r, board.map(|b| pinas_recipes::check_board(&r.manifest, b))))
            .collect()
    }
}

/// Convert a [`Board`] into its UI representation.
pub fn board_summary(b: &Board) -> BoardSummary {
    BoardSummary {
        id: b.id.clone(),
        name: b.name.clone(),
        arch: b.arch.clone(),
        ram_mb: b.ram_mb.clone(),
        capabilities: pinas_protocol::Capability::ALL
            .into_iter()
            .map(|capability| CapabilitySupport { capability, support: b.supports(capability) })
            .collect(),
        verified: b.verified,
    }
}

/// Convert a [`Recipe`] (and optional compatibility verdict) into its UI representation.
pub fn recipe_summary(r: &Recipe, compat: Option<Compatibility>) -> RecipeSummary {
    let m = &r.manifest.recipe;
    let (compat, reasons) = match compat {
        None => (None, vec![]),
        Some(Compatibility::Compatible) => (Some(CompatLevel::Compatible), vec![]),
        Some(Compatibility::Uncertain(w)) => (Some(CompatLevel::Uncertain), w),
        Some(Compatibility::Incompatible(w)) => (Some(CompatLevel::Incompatible), w),
    };
    RecipeSummary {
        id: m.id.clone(),
        name: m.name.clone(),
        version: m.version.clone(),
        category: format!("{:?}", m.category).to_lowercase(),
        summary: m.summary.clone(),
        reboot_required: m.reboot == Reboot::Required,
        high_connection_risk: m.connection_risk == Risk::High,
        compat,
        reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries() {
        let cat = Catalog::builtin();
        let boards = cat.board_summaries();
        let z2w = boards.iter().find(|b| b.id == "pi-zero-2-w").unwrap();
        assert_eq!(z2w.capabilities.len(), pinas_protocol::Capability::ALL.len());
        let pi3 = cat.boards().get("pi-3-b").unwrap();
        let recipes = cat.recipe_summaries(Some(pi3));
        let usb = recipes.iter().find(|r| r.id == "usb-gadget-ethernet").unwrap();
        assert_eq!(usb.compat, Some(CompatLevel::Incompatible));
        assert!(!usb.reasons.is_empty());
        assert!(usb.reboot_required);
        assert!(cat.recipe_summaries(None).iter().all(|r| r.compat.is_none()));
    }

    #[test]
    fn zero_2_w_gets_all_builtin_recipes() {
        let cat = Catalog::builtin();
        let board = cat.boards().get("pi-zero-2-w").unwrap();
        let list = cat.recipes_for(board);
        assert_eq!(list.len(), cat.recipes().len());
        assert!(list.iter().all(|(_, c)| *c == Compatibility::Compatible));
    }

    #[test]
    fn pi_zero_gets_only_usb() {
        let cat = Catalog::builtin();
        let board = cat.boards().get("pi-zero").unwrap();
        let ok: Vec<_> = cat
            .recipes_for(board)
            .into_iter()
            .filter(|(_, c)| c.is_offerable())
            .map(|(r, _)| r.manifest.recipe.id.as_str())
            .collect();
        assert_eq!(ok, vec!["usb-gadget-ethernet", "samba-share", "nfs-export"]);
    }
}
