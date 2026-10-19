// Ported from J/game/domain/object/prefab/implement/subprefab.
pub mod crater_ember_prefab_initializer;
pub mod crater_explosion_prefab_initializer;
pub mod crater_shell_prefab_initializer;
pub mod firework_shell_prefab_initializer;
pub mod magma_fist_prefab_initializer;
pub mod meteor_drop_prefab_initializer;
pub mod titan_fist_prefab_initializer;
pub mod vine_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "crater_ember_prefab",
        Arc::new(crater_ember_prefab_initializer::CraterEmberPrefabInitializer),
    );
    provider.register(
        "crater_explosion_prefab",
        Arc::new(crater_explosion_prefab_initializer::CraterExplosionPrefabInitializer),
    );
    provider.register(
        "crater_shell_prefab",
        Arc::new(crater_shell_prefab_initializer::CraterShellPrefabInitializer),
    );
    provider.register(
        "firework_shell_prefab",
        Arc::new(firework_shell_prefab_initializer::FireworkShellPrefabInitializer),
    );
    provider.register(
        "magma_fist_prefab",
        Arc::new(magma_fist_prefab_initializer::MagmaFistPrefabInitializer),
    );
    provider.register(
        "meteor_drop_prefab",
        Arc::new(meteor_drop_prefab_initializer::MeteorDropPrefabInitializer),
    );
    provider.register(
        "titan_fist_prefab",
        Arc::new(titan_fist_prefab_initializer::TitanFistPrefabInitializer),
    );
    provider.register(
        "vine_prefab",
        Arc::new(vine_prefab_initializer::VinePrefabInitializer),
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
            PrefabType::CraterEmber,
            PrefabType::CraterExplosion,
            PrefabType::CraterShell,
            PrefabType::FireworkShell,
            PrefabType::MagmaFist,
            PrefabType::MeteorDrop,
            PrefabType::TitanFist,
            PrefabType::Vine,
        ] {
            let initializer = provider
                .get(prefab_type)
                .unwrap_or_else(|| panic!("{prefab_type:?}"));
            assert_eq!(initializer.prefab_type(), prefab_type);
        }
    }
}
