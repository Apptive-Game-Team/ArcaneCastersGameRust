//! Port of `J/game/domain/object/prefab/implement/pve/PveVineWitchPrefabInitializer.java`.

use super::simple_pve_boss_initializer::{BossKind, SimplePveBossInitializer, SpawnConfig};
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// The bean `pve_vine_witch_prefab`.
pub fn new() -> SimplePveBossInitializer {
    const BOSS_ATTACK_INTERVAL: f32 = 8.0;
    const BOSS_SPAWN_COUNT: i32 = 2;
    const MAGIC_NAMES: [&str; 2] = ["vine_toss", "vine_colony"];
    SimplePveBossInitializer::with_attack(
        PrefabType::PveVineWitch,
        "pve_vine_witch",
        ElementType::Nature,
        0.0,
        BOSS_ATTACK_INTERVAL,
        7.0,
        vec![
            SpawnConfig {
                prefab_type: PrefabType::LeafSlime,
                interval_sec: BOSS_ATTACK_INTERVAL,
                spawn_count: BOSS_SPAWN_COUNT,
            },
            SpawnConfig {
                prefab_type: PrefabType::WaterSlime,
                interval_sec: BOSS_ATTACK_INTERVAL,
                spawn_count: BOSS_SPAWN_COUNT,
            },
            SpawnConfig {
                prefab_type: PrefabType::VineSpirit,
                interval_sec: BOSS_ATTACK_INTERVAL,
                spawn_count: BOSS_SPAWN_COUNT,
            },
        ],
        MAGIC_NAMES.to_vec(),
    )
    .with_boss_kind(BossKind::VineWitch)
}
