// Ported from J/game/domain/object/prefab/implement/explode.
pub mod abstract_explode_prefab_initializer;
pub mod electric_explode_prefab_initializer;
pub mod fire_explode_prefab_initializer;
pub mod leaf_explode_prefab_initializer;
pub mod magma_explosion_prefab_initializer;
pub mod overgrowth_prefab_initializer;
pub mod razor_gale_prefab_initializer;
pub mod rock_explode_prefab_initializer;
pub mod shock_overload_prefab_initializer;
pub mod water_explode_prefab_initializer;
pub mod water_explosion_prefab_initializer;
pub mod wind_explode_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "electric_explode_prefab",
        Arc::new(electric_explode_prefab_initializer::ElectricExplodePrefabInitializer::default()),
    );
    provider.register(
        "fire_explode_prefab",
        Arc::new(fire_explode_prefab_initializer::FireExplodePrefabInitializer::default()),
    );
    provider.register(
        "leaf_explode_prefab",
        Arc::new(leaf_explode_prefab_initializer::LeafExplodePrefabInitializer::default()),
    );
    provider.register(
        "magma_explosion_prefab",
        Arc::new(magma_explosion_prefab_initializer::MagmaExplosionPrefabInitializer),
    );
    provider.register(
        "overgrowth_prefab",
        Arc::new(overgrowth_prefab_initializer::OvergrowthPrefabInitializer),
    );
    provider.register(
        "razor_gale_prefab",
        Arc::new(razor_gale_prefab_initializer::RazorGalePrefabInitializer),
    );
    provider.register(
        "rock_explode_prefab",
        Arc::new(rock_explode_prefab_initializer::RockExplodePrefabInitializer::default()),
    );
    provider.register(
        "shock_overload_prefab",
        Arc::new(shock_overload_prefab_initializer::ShockOverloadPrefabInitializer),
    );
    provider.register(
        "water_explode_prefab",
        Arc::new(water_explode_prefab_initializer::WaterExplodePrefabInitializer::default()),
    );
    provider.register(
        "water_explosion_prefab",
        Arc::new(water_explosion_prefab_initializer::WaterExplosionPrefabInitializer),
    );
    provider.register(
        "wind_explode_prefab",
        Arc::new(wind_explode_prefab_initializer::WindExplodePrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    #[test]
    fn every_prefab_resolves_to_its_own_initializer_by_bean_name() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);
        for prefab_type in [
            PrefabType::ElectricExplode,
            PrefabType::FireExplode,
            PrefabType::LeafExplode,
            PrefabType::RockExplode,
            PrefabType::WaterExplode,
            PrefabType::MagmaExplosion,
            PrefabType::Overgrowth,
            PrefabType::RazorGale,
            PrefabType::ShockOverload,
            PrefabType::WaterExplosion,
            PrefabType::WindExplode,
        ] {
            let initializer = provider
                .get(prefab_type)
                .unwrap_or_else(|| panic!("{prefab_type:?}"));
            assert_eq!(initializer.prefab_type(), prefab_type);
        }
    }
}
