// Ported from J/game/domain/object/prefab/implement/lightning.
pub mod electric_field_prefab_initializer;
pub mod electric_shot_prefab_initializer;
pub mod electric_slime_prefab_initializer;
pub mod electric_summon_prefab_initializer;
pub mod lightning_cloud_prefab_initializer;
pub mod storm_stag_prefab_initializer;
pub mod zap_mouse_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "zap_mouse_prefab",
        Arc::new(zap_mouse_prefab_initializer::ZapMousePrefabInitializer),
    );
    provider.register(
        "electric_slime_prefab",
        Arc::new(electric_slime_prefab_initializer::ElectricSlimePrefabInitializer),
    );
    provider.register(
        "electric_shot_prefab",
        Arc::new(electric_shot_prefab_initializer::ElectricShotPrefabInitializer),
    );
    provider.register(
        "storm_stag_prefab",
        Arc::new(storm_stag_prefab_initializer::StormStagPrefabInitializer),
    );
    provider.register(
        "lightning_cloud_prefab",
        Arc::new(lightning_cloud_prefab_initializer::LightningCloudPrefabInitializer),
    );
    provider.register(
        "electric_field_prefab",
        Arc::new(electric_field_prefab_initializer::ElectricFieldPrefabInitializer),
    );
    provider.register(
        "electric_summon_prefab",
        Arc::new(electric_summon_prefab_initializer::ElectricSummonPrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_every_lightning_prefab_under_its_java_bean_name() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);

        use crate::game::domain::object::prefab::prefab_type::PrefabType as P;
        for prefab_type in [
            P::ZapMouse,
            P::ElectricSlime,
            P::ElectricShot,
            P::StormStag,
            P::LightningCloud,
            P::ElectricField,
            P::ElectricSummon,
        ] {
            assert!(provider.contains(prefab_type), "{prefab_type:?}");
        }
    }
}
