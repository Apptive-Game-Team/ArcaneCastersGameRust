// Ported from J/game/domain/object/prefab/implement/misc/third.
pub mod cloud_dragon_prefab_initializer;
pub mod evil_ent_prefab_initializer;
pub mod sapling_golem_prefab_initializer;
pub mod thunder_bird_prefab_initializer;
pub mod tree_golem_prefab_initializer;
pub mod vine_spirit_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "cloud_dragon_prefab",
        Arc::new(cloud_dragon_prefab_initializer::CloudDragonPrefabInitializer),
    );
    provider.register(
        "evil_ent_prefab",
        Arc::new(evil_ent_prefab_initializer::EvilEntPrefabInitializer),
    );
    provider.register(
        "thunder_bird_prefab",
        Arc::new(thunder_bird_prefab_initializer::ThunderBirdPrefabInitializer),
    );
    provider.register(
        "sapling_golem_prefab",
        Arc::new(sapling_golem_prefab_initializer::SaplingGolemPrefabInitializer),
    );
    provider.register(
        "tree_golem_prefab",
        Arc::new(tree_golem_prefab_initializer::TreeGolemPrefabInitializer),
    );
    provider.register(
        "vine_spirit_prefab",
        Arc::new(vine_spirit_prefab_initializer::VineSpiritPrefabInitializer),
    );
}
