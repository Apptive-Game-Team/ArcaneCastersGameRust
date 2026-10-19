// Ported from J/game/domain/object/prefab/implement/build.
pub mod bubble_generator_prefab_initializer;
pub mod crater_prefab_initializer;
pub mod dragon_tower_prefab_initializer;
pub mod electric_tower_prefab_initializer;
pub mod firework_tower_prefab_initializer;
pub mod grass_generator_prefab_initializer;
pub mod life_tree_prefab_initializer;
pub mod rallying_totem_prefab_initializer;
pub mod repair_totem_prefab_initializer;
pub mod rock_turret_prefab_initializer;
pub mod shock_trap_prefab_initializer;
pub mod titan_remnant_prefab_initializer;
pub mod wind_totem_prefab_initializer;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "bubble_generator_prefab",
        Arc::new(bubble_generator_prefab_initializer::BubbleGeneratorPrefabInitializer),
    );
    provider.register(
        "crater_prefab",
        Arc::new(crater_prefab_initializer::CraterPrefabInitializer),
    );
    provider.register(
        "dragon_tower_prefab",
        Arc::new(dragon_tower_prefab_initializer::DragonTowerPrefabInitializer),
    );
    provider.register(
        "electric_tower_prefab",
        Arc::new(electric_tower_prefab_initializer::ElectricTowerPrefabInitializer),
    );
    provider.register(
        "firework_tower_prefab",
        Arc::new(firework_tower_prefab_initializer::FireworkTowerPrefabInitializer),
    );
    provider.register(
        "grass_generator_prefab",
        Arc::new(grass_generator_prefab_initializer::GrassGeneratorPrefabInitializer),
    );
    provider.register(
        "life_tree_prefab",
        Arc::new(life_tree_prefab_initializer::LifeTreePrefabInitializer),
    );
    provider.register(
        "rallying_totem_prefab",
        Arc::new(rallying_totem_prefab_initializer::RallyingTotemPrefabInitializer),
    );
    provider.register(
        "repair_totem_prefab",
        Arc::new(repair_totem_prefab_initializer::RepairTotemPrefabInitializer),
    );
    provider.register(
        "rock_turret_prefab",
        Arc::new(rock_turret_prefab_initializer::RockTurretPrefabInitializer),
    );
    provider.register(
        "shock_trap_prefab",
        Arc::new(shock_trap_prefab_initializer::ShockTrapPrefabInitializer),
    );
    provider.register(
        "titan_remnant_prefab",
        Arc::new(titan_remnant_prefab_initializer::TitanRemnantPrefabInitializer),
    );
    provider.register(
        "wind_totem_prefab",
        Arc::new(wind_totem_prefab_initializer::WindTotemPrefabInitializer),
    );
}
