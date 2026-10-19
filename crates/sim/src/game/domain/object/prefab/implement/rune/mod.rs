// Ported from J/game/domain/object/prefab/implement/rune.
pub mod abstract_rune_prefab_initializer;
pub mod fire_rune_prefab_initializer;
pub mod lightning_rune_prefab_initializer;
pub mod nature_rune_prefab_initializer;
pub mod rock_rune_prefab_initializer;
pub mod water_rune_prefab_initializer;
pub mod wind_rune_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "fire_rune_prefab",
        Arc::new(fire_rune_prefab_initializer::FireRunePrefabInitializer::default()),
    );
    provider.register(
        "lightning_rune_prefab",
        Arc::new(lightning_rune_prefab_initializer::LightningRunePrefabInitializer::default()),
    );
    provider.register(
        "nature_rune_prefab",
        Arc::new(nature_rune_prefab_initializer::NatureRunePrefabInitializer::default()),
    );
    provider.register(
        "rock_rune_prefab",
        Arc::new(rock_rune_prefab_initializer::RockRunePrefabInitializer::default()),
    );
    provider.register(
        "water_rune_prefab",
        Arc::new(water_rune_prefab_initializer::WaterRunePrefabInitializer::default()),
    );
    provider.register(
        "wind_rune_prefab",
        Arc::new(wind_rune_prefab_initializer::WindRunePrefabInitializer::default()),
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
            PrefabType::FireRune,
            PrefabType::LightningRune,
            PrefabType::NatureRune,
            PrefabType::RockRune,
            PrefabType::WaterRune,
            PrefabType::WindRune,
        ] {
            let initializer = provider
                .get(prefab_type)
                .unwrap_or_else(|| panic!("{prefab_type:?}"));
            assert_eq!(initializer.prefab_type(), prefab_type);
        }
    }
}
