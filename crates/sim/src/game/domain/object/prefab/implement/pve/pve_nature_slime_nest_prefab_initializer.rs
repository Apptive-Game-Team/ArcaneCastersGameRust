//! Port of `J/game/domain/object/prefab/implement/pve/PveNatureSlimeNestPrefabInitializer.java`.

use super::simple_pve_boss_initializer::{SimplePveBossInitializer, SpawnConfig};
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// The bean `pve_nature_slime_nest_prefab`.
pub fn new() -> SimplePveBossInitializer {
    const BOSS_ATTACK_INTERVAL: f32 = 10.0;
    const BOSS_SPAWN_COUNT: i32 = 1;
    SimplePveBossInitializer::new(
        PrefabType::PveNatureSlimeNest,
        "pve_nature_slime_nest",
        ElementType::Nature,
        vec![SpawnConfig {
            prefab_type: PrefabType::LeafSlime,
            interval_sec: BOSS_ATTACK_INTERVAL,
            spawn_count: BOSS_SPAWN_COUNT,
        }],
        Vec::new(),
    )
}
