//! PiNAS core.
//!
//! The only crate that composes adapters (see the dependency rules in
//! `docs/ARCHITECTURE.md` §5). Phase 1 adds `DeviceManager`, `SessionPool` and
//! `JobRunner`; Phase 3 adds the recipe executor. For now it exposes the
//! [`Catalog`]: which recipes a given board can run.

pub use pinas_agent as agent;
pub use pinas_boards as boards;
pub use pinas_discovery as discovery;
pub use pinas_protocol as protocol;
pub use pinas_recipes as recipes;
pub use pinas_ssh as ssh;
pub use pinas_store as store;

use pinas_boards::{Board, BoardDb};
use pinas_recipes::{Compatibility, Recipe};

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
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(ok, vec!["usb-gadget-ethernet"]);
    }
}
