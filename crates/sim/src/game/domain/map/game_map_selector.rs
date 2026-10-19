//! Port of `J/game/domain/map/GameMapSelector.java`.

use crate::game::config::game_map_properties::{GameMapProperties, Selection};
use crate::game::domain::map::game_map::GameMap;
use crate::game::domain::session_type::SessionType;
use crate::game::util::random::RandomGenerator;

/// `PveScenarioRepository.findMapType`: the map of the stage a scenario belongs to. `ac-data`
/// implements it.
pub trait ScenarioMapTypes {
    fn find_map_type(&self, scenario_id: i64) -> Option<GameMap>;
}

/// Decides the map of a match, once, before the session object exists. PVE reads the map of the
/// stage the scenario belongs to (`stages.map_type`), `GRASSLAND` when the scenario has no stage.
/// Every other session type follows [`GameMapProperties`]: a forced map, or a fair coin per match
/// between `GRASSLAND` and `RIVER` when random.
pub struct GameMapSelector<'a> {
    properties: GameMapProperties,
    random: &'a mut dyn RandomGenerator,
    pve_scenario_repository: &'a dyn ScenarioMapTypes,
}

impl<'a> GameMapSelector<'a> {
    /// The random source is a parameter so that a test can fix it; production passes a
    /// `JavaRandom::from_entropy()`, as Java uses `new Random()`.
    pub fn new(
        properties: GameMapProperties,
        random: &'a mut dyn RandomGenerator,
        pve_scenario_repository: &'a dyn ScenarioMapTypes,
    ) -> Self {
        Self {
            properties,
            random,
            pve_scenario_repository,
        }
    }

    pub fn choose(&mut self, session_type: SessionType, scenario_id: Option<i64>) -> GameMap {
        if session_type == SessionType::PVE {
            return scenario_id
                .and_then(|id| self.pve_scenario_repository.find_map_type(id))
                .unwrap_or(GameMap::Grassland);
        }
        if session_type == SessionType::Playground {
            // The developer playground clears everything but the players and the wall when it
            // resets, so river objects would vanish while the river terrain stayed. It is a test
            // bench, not a match.
            return GameMap::Grassland;
        }
        match self.properties.selection {
            Selection::Grassland => GameMap::Grassland,
            Selection::River => GameMap::River,
            Selection::Random => {
                if self.random.next_boolean() {
                    GameMap::River
                } else {
                    GameMap::Grassland
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashMap;

    struct FixedCoin {
        value: bool,
        calls: Cell<i32>,
    }

    impl RandomGenerator for FixedCoin {
        fn next_int(&mut self) -> i32 {
            unreachable!()
        }
        fn next_long(&mut self) -> i64 {
            unreachable!()
        }
        fn next_boolean(&mut self) -> bool {
            self.calls.set(self.calls.get() + 1);
            self.value
        }
    }

    #[derive(Default)]
    struct Repository {
        maps: HashMap<i64, GameMap>,
        reads: Cell<i32>,
    }

    impl ScenarioMapTypes for Repository {
        fn find_map_type(&self, scenario_id: i64) -> Option<GameMap> {
            self.reads.set(self.reads.get() + 1);
            self.maps.get(&scenario_id).copied()
        }
    }

    fn choose(
        selection: Selection,
        coin: bool,
        repository: &Repository,
        session_type: SessionType,
        scenario_id: Option<i64>,
    ) -> (GameMap, i32) {
        let mut random = FixedCoin {
            value: coin,
            calls: Cell::new(0),
        };
        let map = GameMapSelector::new(
            GameMapProperties::new(Some(selection)),
            &mut random,
            repository,
        )
        .choose(session_type, scenario_id);
        (map, random.calls.get())
    }

    #[test]
    fn a_fixed_random_source_gives_both_maps_for_pvp_and_practice() {
        let repository = Repository::default();
        for session_type in [SessionType::PVP, SessionType::Practice] {
            assert_eq!(
                choose(Selection::Random, true, &repository, session_type, None).0,
                GameMap::River
            );
            assert_eq!(
                choose(Selection::Random, false, &repository, session_type, None).0,
                GameMap::Grassland
            );
        }
    }

    #[test]
    fn forcing_a_map_ignores_the_random_source() {
        let repository = Repository::default();
        assert_eq!(
            choose(
                Selection::Grassland,
                true,
                &repository,
                SessionType::PVP,
                None
            ),
            (GameMap::Grassland, 0)
        );
        assert_eq!(
            choose(
                Selection::River,
                false,
                &repository,
                SessionType::Practice,
                None
            ),
            (GameMap::River, 0)
        );
    }

    #[test]
    fn the_developer_playground_is_always_grassland() {
        let repository = Repository::default();
        for selection in Selection::VALUES {
            assert_eq!(
                choose(selection, true, &repository, SessionType::Playground, None).0,
                GameMap::Grassland
            );
        }
    }

    #[test]
    fn pve_takes_the_map_of_the_stage_whatever_the_selection_says() {
        let mut repository = Repository::default();
        repository.maps.insert(7, GameMap::Forest);
        assert_eq!(
            choose(
                Selection::Random,
                true,
                &repository,
                SessionType::PVE,
                Some(7)
            ),
            (GameMap::Forest, 0)
        );
        assert_eq!(
            choose(
                Selection::River,
                true,
                &repository,
                SessionType::PVE,
                Some(7)
            )
            .0,
            GameMap::Forest
        );
        assert_eq!(
            choose(
                Selection::River,
                true,
                &repository,
                SessionType::PVE,
                Some(8)
            )
            .0,
            GameMap::Grassland
        );
        assert_eq!(
            choose(Selection::River, true, &repository, SessionType::PVE, None).0,
            GameMap::Grassland
        );
    }

    #[test]
    fn non_pve_sessions_do_not_read_the_database() {
        let repository = Repository::default();
        choose(
            Selection::Random,
            true,
            &repository,
            SessionType::PVP,
            Some(7),
        );
        assert_eq!(repository.reads.get(), 0);
    }

    #[test]
    fn the_selection_defaults_to_random_and_the_names_are_the_contract() {
        assert_eq!(GameMapProperties::new(None).selection, Selection::Random);
        let names: Vec<&str> = GameMap::VALUES.iter().map(|map| map.name()).collect();
        assert_eq!(names, ["GRASSLAND", "RIVER", "FORTRESS", "GATE", "FOREST"]);
    }

    #[test]
    fn only_the_river_has_terrain() {
        assert!(std::ptr::eq(
            GameMap::River.terrain(),
            Terrain::river_layout()
        ));
        for map in [
            GameMap::Grassland,
            GameMap::Fortress,
            GameMap::Gate,
            GameMap::Forest,
        ] {
            assert!(std::ptr::eq(map.terrain(), Terrain::none()));
        }
    }

    use crate::game::domain::map::terrain::Terrain;
}
