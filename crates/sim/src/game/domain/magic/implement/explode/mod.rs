// Ported from J/game/domain/magic/implement/explode.
pub mod abstract_explosion_magic;
pub mod lightning_explosion_magic;
pub mod magma_explosion_magic;
pub mod overgrowth_magic;
pub mod razor_gale_magic;
pub mod rock_blast_magic;
pub mod sand_storm_magic;
pub mod shock_overload_magic;
pub mod vine_world_magic;
pub mod water_explosion_magic;
pub mod wind_explosion_magic;

pub use abstract_explosion_magic::AbstractExplosionMagic;

use std::sync::Arc;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(registry: &mut MagicRegistry) {
    registry.register(
        "lightning_explosion",
        Arc::new(lightning_explosion_magic::LightningExplosionMagic::default()),
    );
    registry.register(
        "magma_explosion",
        Arc::new(magma_explosion_magic::MagmaExplosionMagic::default()),
    );
    registry.register(
        "overgrowth",
        Arc::new(overgrowth_magic::OvergrowthMagic::default()),
    );
    registry.register(
        "razor_gale",
        Arc::new(razor_gale_magic::RazorGaleMagic::default()),
    );
    registry.register("rock_blast", Arc::new(rock_blast_magic::RockBlastMagic));
    registry.register(
        "sand_storm",
        Arc::new(sand_storm_magic::SandStormMagic::default()),
    );
    registry.register(
        "shock_overload",
        Arc::new(shock_overload_magic::ShockOverloadMagic::default()),
    );
    registry.register("vine_world", Arc::new(vine_world_magic::VineWorldMagic));
    registry.register(
        "water_explosion",
        Arc::new(water_explosion_magic::WaterExplosionMagic::default()),
    );
    registry.register(
        "wind_explosion",
        Arc::new(wind_explosion_magic::WindExplosionMagic::default()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_every_magic_under_its_java_bean_name() {
        let mut registry = MagicRegistry::new();
        register(&mut registry);
        for bean_name in [
            "lightning_explosion",
            "magma_explosion",
            "overgrowth",
            "razor_gale",
            "rock_blast",
            "sand_storm",
            "shock_overload",
            "vine_world",
            "water_explosion",
            "wind_explosion",
        ] {
            assert!(registry.contains_bean(bean_name), "{bean_name}");
        }
    }
}
