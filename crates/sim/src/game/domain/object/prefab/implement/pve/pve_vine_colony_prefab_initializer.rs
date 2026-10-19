//! Port of `J/game/domain/object/prefab/implement/pve/PveVineColonyPrefabInitializer.java`.

use super::simple_pve_boss_initializer::{SimplePveBossInitializer, SpawnConfig};
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// The bean `pve_vine_colony_prefab`.
pub fn new() -> SimplePveBossInitializer {
    const BOSS_SPAWN_INTERVAL: f32 = 10.0;
    const BOSS_SPAWN_COUNT: i32 = 2;
    SimplePveBossInitializer::new(
        PrefabType::PveVineColony,
        "vine_colony",
        ElementType::Nature,
        vec![
            SpawnConfig {
                prefab_type: PrefabType::LeafSlime,
                interval_sec: BOSS_SPAWN_INTERVAL,
                spawn_count: BOSS_SPAWN_COUNT,
            },
            SpawnConfig {
                prefab_type: PrefabType::WaterSlime,
                interval_sec: BOSS_SPAWN_INTERVAL,
                spawn_count: BOSS_SPAWN_COUNT,
            },
            SpawnConfig {
                prefab_type: PrefabType::VineSpirit,
                interval_sec: BOSS_SPAWN_INTERVAL,
                spawn_count: BOSS_SPAWN_COUNT,
            },
        ],
        // Java asks for "vine", which no bean has, so the colony never cast; "vine" is the old
        // name of vine_toss (its indicator still reads the `vine` object).
        vec!["vine_toss"],
    )
}
