// Ported from J/game/domain/object/prefab/implement/terrain.
pub mod river_bridge_prefab_initializer;
pub mod river_water_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "river_bridge_prefab",
        Arc::new(river_bridge_prefab_initializer::RiverBridgePrefabInitializer),
    );
    provider.register(
        "river_water_prefab",
        Arc::new(river_water_prefab_initializer::RiverWaterPrefabInitializer),
    );
}
