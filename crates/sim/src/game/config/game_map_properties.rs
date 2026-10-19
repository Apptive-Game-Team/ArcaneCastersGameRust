//! Port of `J/game/config/GameMapProperties.java`.
//!
//! Which map a PVP, practice or bot match gets. `RANDOM` (the default) lets `GameMapSelector`
//! pick between `GRASSLAND` and `RIVER` with equal chance for every match; `GRASSLAND` or `RIVER`
//! forces one, which is how a maintainer reproduces a map locally. Property:
//! `game.map.selection`, environment variable `GAME_MAP_SELECTION`. PVE matches ignore it: their
//! map comes from the stage.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum Selection {
    #[default]
    Random,
    Grassland,
    River,
}

impl Selection {
    pub const VALUES: [Selection; 3] = [Selection::Random, Selection::Grassland, Selection::River];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameMapProperties {
    pub selection: Selection,
}

impl GameMapProperties {
    /// `None` falls back to `RANDOM`, as the Java record constructor does.
    pub fn new(selection: Option<Selection>) -> Self {
        Self {
            selection: selection.unwrap_or_default(),
        }
    }
}
