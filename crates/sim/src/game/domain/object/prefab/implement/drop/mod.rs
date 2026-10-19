// Ported from J/game/domain/object/prefab/implement/drop.
pub mod abstract_drop_prefab_initializer;
pub mod fire_drop_prefab_initializer;
pub mod frenzy_totem_prefab_initializer;
pub mod leafair_prefab_initializer;
pub mod nature_drop_prefab_initializer;
pub mod rallying_totem_prefab_initializer;
pub mod rock_drop_prefab_initializer;
pub mod wind_drop_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "fire_drop_prefab",
        Arc::new(fire_drop_prefab_initializer::FireDropPrefabInitializer::default()),
    );
    provider.register(
        "frenzy_totem_prefab",
        Arc::new(frenzy_totem_prefab_initializer::FrenzyTotemPrefabInitializer),
    );
    provider.register(
        "leafair_prefab",
        Arc::new(leafair_prefab_initializer::LeafairPrefabInitializer),
    );
    provider.register(
        "nature_drop_prefab",
        Arc::new(nature_drop_prefab_initializer::NatureDropPrefabInitializer::default()),
    );
    provider.register(
        "rallying_totem_prefab",
        Arc::new(rallying_totem_prefab_initializer::RallyingTotemPrefabInitializer),
    );
    provider.register(
        "rock_drop_prefab",
        Arc::new(rock_drop_prefab_initializer::RockDropPrefabInitializer::default()),
    );
    provider.register(
        "wind_drop_prefab",
        Arc::new(wind_drop_prefab_initializer::WindDropPrefabInitializer::default()),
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
            PrefabType::FireDrop,
            PrefabType::NatureDrop,
            PrefabType::RockDrop,
            PrefabType::WindDrop,
            PrefabType::FrenzyTotem,
            PrefabType::Leafair,
            PrefabType::RallyingTotem,
        ] {
            let initializer = provider
                .get(prefab_type)
                .unwrap_or_else(|| panic!("{prefab_type:?}"));
            assert_eq!(initializer.prefab_type(), prefab_type);
        }
    }
}
