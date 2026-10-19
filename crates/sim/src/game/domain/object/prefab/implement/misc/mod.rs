// Ported from J/game/domain/object/prefab/implement/misc.
pub mod wall_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "wall_prefab",
        Arc::new(wall_prefab_initializer::WallPrefabInitializer),
    );
}
