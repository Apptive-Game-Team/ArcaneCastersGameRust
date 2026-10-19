// Ported from J/game/domain/magic/implement/build.
pub mod abstract_summon_magic;
pub mod cannon_magic;
pub mod fire_slime_nest_magic;
pub mod healing_totem_magic;
pub mod lightning_slime_nest_magic;
pub mod mana_well_magic;
pub mod nature_slime_nest_magic;
pub mod pve_water_slime_nest_magic;
pub mod rallying_totem_magic;
pub mod repair_totem_magic;
pub mod rock_slime_nest_magic;
pub mod seed_nest_magic;
pub mod titan_remnant_magic;
pub mod tower_magic;
pub mod towerback_magic;
pub mod twocard;
pub mod vine_colony_magic;
pub mod wind_slime_nest_magic;

#[cfg(test)]
mod tests;

pub use abstract_summon_magic::AbstractSummonMagic;

use std::sync::Arc;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(registry: &mut MagicRegistry) {
    registry.register("cannon", Arc::new(cannon_magic::CannonMagic::new()));
    registry.register(
        "fire_slime_nest",
        Arc::new(fire_slime_nest_magic::FireSlimeNestMagic::new()),
    );
    registry.register(
        "healing_totem",
        Arc::new(healing_totem_magic::HealingTotemMagic::new()),
    );
    registry.register(
        "lightning_slime_nest",
        Arc::new(lightning_slime_nest_magic::LightningSlimeNestMagic::new()),
    );
    registry.register("mana_well", Arc::new(mana_well_magic::ManaWellMagic::new()));
    registry.register(
        "nature_slime_nest",
        Arc::new(nature_slime_nest_magic::NatureSlimeNestMagic::new()),
    );
    registry.register(
        "pve_water_slime_nest",
        Arc::new(pve_water_slime_nest_magic::PveWaterSlimeNestMagic::new()),
    );
    registry.register(
        "rallying_totem",
        Arc::new(rallying_totem_magic::RallyingTotemMagic::new()),
    );
    registry.register(
        "repair_totem",
        Arc::new(repair_totem_magic::RepairTotemMagic::new()),
    );
    registry.register(
        "rock_slime_nest",
        Arc::new(rock_slime_nest_magic::RockSlimeNestMagic::new()),
    );
    registry.register("seed_nest", Arc::new(seed_nest_magic::SeedNestMagic::new()));
    registry.register(
        "titan_remnant",
        Arc::new(titan_remnant_magic::TitanRemnantMagic::new()),
    );
    registry.register("tower", Arc::new(tower_magic::TowerMagic::new()));
    registry.register(
        "towerback",
        Arc::new(towerback_magic::TowerbackMagic::new()),
    );
    registry.register(
        "vine_colony",
        Arc::new(vine_colony_magic::VineColonyMagic::new()),
    );
    registry.register(
        "wind_slime_nest",
        Arc::new(wind_slime_nest_magic::WindSlimeNestMagic::new()),
    );
    twocard::register(registry);
}
