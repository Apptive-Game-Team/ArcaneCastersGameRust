// Ported from J/game/domain/object/prefab/implement/pve.
pub mod pve_brick_golem_prefab_initializer;
pub mod pve_corrupted_vine_spirit_prefab_initializer;
pub mod pve_corrupted_wind_spirit_prefab_initializer;
pub mod pve_dimension_toad_prefab_initializer;
pub mod pve_evil_ent_prefab_initializer;
pub mod pve_fire_tadpole_prefab_initializer;
pub mod pve_lightning_tadpole_prefab_initializer;
pub mod pve_nature_slime_nest_prefab_initializer;
pub mod pve_vine_colony_prefab_initializer;
pub mod pve_vine_witch_prefab_initializer;
pub mod pve_water_slime_nest_prefab_initializer;
pub mod simple_pve_boss_initializer;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "pve_brick_golem_prefab",
        Arc::new(pve_brick_golem_prefab_initializer::PveBrickGolemPrefabInitializer),
    );
    provider.register(
        "pve_corrupted_vine_spirit_prefab",
        Arc::new(
            pve_corrupted_vine_spirit_prefab_initializer::PveCorruptedVineSpiritPrefabInitializer,
        ),
    );
    provider.register(
        "pve_corrupted_wind_spirit_prefab",
        Arc::new(
            pve_corrupted_wind_spirit_prefab_initializer::PveCorruptedWindSpiritPrefabInitializer,
        ),
    );
    provider.register(
        "pve_dimension_toad_prefab",
        Arc::new(pve_dimension_toad_prefab_initializer::PveDimensionToadPrefabInitializer),
    );
    provider.register(
        "pve_evil_ent_prefab",
        Arc::new(pve_evil_ent_prefab_initializer::PveEvilEntPrefabInitializer),
    );
    provider.register(
        "pve_fire_tadpole_prefab",
        Arc::new(pve_fire_tadpole_prefab_initializer::PveFireTadpolePrefabInitializer),
    );
    provider.register(
        "pve_lightning_tadpole_prefab",
        Arc::new(pve_lightning_tadpole_prefab_initializer::PveLightningTadpolePrefabInitializer),
    );
    provider.register(
        "pve_nature_slime_nest_prefab",
        Arc::new(pve_nature_slime_nest_prefab_initializer::new()),
    );
    provider.register(
        "pve_vine_colony_prefab",
        Arc::new(pve_vine_colony_prefab_initializer::new()),
    );
    provider.register(
        "pve_vine_witch_prefab",
        Arc::new(pve_vine_witch_prefab_initializer::new()),
    );
    provider.register(
        "pve_water_slime_nest_prefab",
        Arc::new(pve_water_slime_nest_prefab_initializer::new()),
    );
}
