//! Port of `J/game/domain/map/GameMap.java`.

use serde::{Deserialize, Serialize};

use super::terrain::Terrain;

/// The map kind of one match, sent to the client as `mapType`. Only `RIVER` has terrain (a river
/// across the middle with two bridges); the other four have none and only name the look the
/// client draws. PVP, practice and bot matches get `GRASSLAND` or `RIVER`; `FORTRESS`, `GATE` and
/// `FOREST` come only from `stages.map_type` for PVE. `GameMapSelector` decides it once, before
/// the session is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum GameMap {
    Grassland,
    River,
    Fortress,
    Gate,
    Forest,
}

impl GameMap {
    pub const VALUES: [GameMap; 5] = [
        GameMap::Grassland,
        GameMap::River,
        GameMap::Fortress,
        GameMap::Gate,
        GameMap::Forest,
    ];

    /// `name()`: the Java constant name, which is also the wire and database spelling.
    pub const fn name(self) -> &'static str {
        match self {
            GameMap::Grassland => "GRASSLAND",
            GameMap::River => "RIVER",
            GameMap::Fortress => "FORTRESS",
            GameMap::Gate => "GATE",
            GameMap::Forest => "FOREST",
        }
    }

    /// `GameMap.valueOf(name)`.
    pub fn value_of(name: &str) -> Option<GameMap> {
        Self::VALUES.into_iter().find(|map| map.name() == name)
    }

    pub fn terrain(self) -> &'static Terrain {
        if self == GameMap::River {
            Terrain::river_layout()
        } else {
            Terrain::none()
        }
    }
}
