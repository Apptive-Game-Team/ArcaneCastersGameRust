// Ported from J/game/domain/magic/implement/build/twocard.
pub mod bubble_generator_magic;
pub mod crater_magic;
pub mod dragon_tower_magic;
pub mod electric_tower_magic;
pub mod firework_tower_magic;
pub mod grass_generator_magic;
pub mod life_tree_magic;
pub mod rock_turret_magic;
pub mod shock_trap_magic;
pub mod wind_totem_magic;

use std::sync::Arc;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(registry: &mut MagicRegistry) {
    registry.register(
        "bubble_generator",
        Arc::new(bubble_generator_magic::BubbleGeneratorMagic::new()),
    );
    registry.register("crater", Arc::new(crater_magic::CraterMagic::new()));
    registry.register(
        "dragon_tower",
        Arc::new(dragon_tower_magic::DragonTowerMagic::new()),
    );
    registry.register(
        "electric_tower",
        Arc::new(electric_tower_magic::ElectricTowerMagic::new()),
    );
    registry.register(
        "firework_tower",
        Arc::new(firework_tower_magic::FireworkTowerMagic::new()),
    );
    registry.register(
        "grass_generator",
        Arc::new(grass_generator_magic::GrassGeneratorMagic::new()),
    );
    registry.register("life_tree", Arc::new(life_tree_magic::LifeTreeMagic::new()));
    registry.register(
        "rock_turret",
        Arc::new(rock_turret_magic::RockTurretMagic::new()),
    );
    registry.register(
        "shock_trap",
        Arc::new(shock_trap_magic::ShockTrapMagic::new()),
    );
    registry.register(
        "wind_totem",
        Arc::new(wind_totem_magic::WindTotemMagic::new()),
    );
}
