//! Which map a PVP, practice or bot match gets. `Random` (the default) lets the map selector
//! pick between `GRASSLAND` and `RIVER` with equal chance for every match; `Grassland` or
//! `River` forces one, which is how a maintainer reproduces a map locally. Property
//! `game.map.selection`, environment variable `GAME_MAP_SELECTION`. PVE matches ignore it:
//! their map comes from the stage.

use crate::config::property_source::{ConfigError, PropertySource};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Selection {
    #[default]
    Random,
    Grassland,
    River,
}

impl Selection {
    /// Spring's lenient enum binding: case and `-`/`_` are ignored.
    pub fn parse(value: &str) -> Option<Selection> {
        let normalized: String = value
            .trim()
            .chars()
            .filter(|c| *c != '-' && *c != '_')
            .collect::<String>()
            .to_ascii_uppercase();
        match normalized.as_str() {
            "RANDOM" => Some(Selection::Random),
            "GRASSLAND" => Some(Selection::Grassland),
            "RIVER" => Some(Selection::River),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GameMapProperties {
    pub selection: Selection,
}

impl GameMapProperties {
    pub fn from_source(source: &PropertySource) -> Result<GameMapProperties, ConfigError> {
        let selection = match source.get("GAME_MAP_SELECTION") {
            None => Selection::Random,
            Some(value) if value.trim().is_empty() => Selection::Random,
            Some(value) => Selection::parse(value).ok_or_else(|| ConfigError {
                key: "GAME_MAP_SELECTION".to_string(),
                value: value.to_string(),
                reason: "expected RANDOM, GRASSLAND or RIVER".to_string(),
            })?,
        };
        Ok(GameMapProperties { selection })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_binds_leniently() {
        assert_eq!(Selection::parse("river"), Some(Selection::River));
        assert_eq!(Selection::parse("Grass-Land"), Some(Selection::Grassland));
        assert_eq!(Selection::parse("desert"), None);
    }
}
