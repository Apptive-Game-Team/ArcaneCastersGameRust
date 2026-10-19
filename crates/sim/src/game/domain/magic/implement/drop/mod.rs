// Ported from J/game/domain/magic/implement/drop.
pub mod abstract_drop_magic;
pub mod chicken_commando_magic;
pub mod fire_drop_magic;
pub mod frenzy_magic;
pub mod leafair_magic;
pub mod lightning_drop_magic;
pub mod meteor_shower_magic;
pub mod nature_drop_magic;
pub mod rallying_totem_magic;
pub mod rock_drop_magic;
pub mod wind_drop_magic;

pub use abstract_drop_magic::AbstractDropMagic;

use std::sync::Arc;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(registry: &mut MagicRegistry) {
    registry.register(
        "chicken_commando",
        Arc::new(chicken_commando_magic::ChickenCommandoMagic),
    );
    registry.register(
        "fire_drop",
        Arc::new(fire_drop_magic::FireDropMagic::default()),
    );
    registry.register(
        "frenzy_totem",
        Arc::new(frenzy_magic::FrenzyMagic::default()),
    );
    registry.register("leafair", Arc::new(leafair_magic::LeafairMagic::default()));
    registry.register(
        "lightning_drop",
        Arc::new(lightning_drop_magic::LightningDropMagic::default()),
    );
    registry.register(
        "meteor_shower",
        Arc::new(meteor_shower_magic::MeteorShowerMagic::default()),
    );
    registry.register(
        "nature_drop",
        Arc::new(nature_drop_magic::NatureDropMagic::default()),
    );
    registry.register(
        "rallying_totem",
        Arc::new(rallying_totem_magic::RallyingTotemMagic::new()),
    );
    registry.register(
        "rock_drop",
        Arc::new(rock_drop_magic::RockDropMagic::default()),
    );
    registry.register(
        "wind_drop",
        Arc::new(wind_drop_magic::WindDropMagic::default()),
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
            "fire_drop",
            "frenzy_totem",
            "leafair",
            "lightning_drop",
            "meteor_shower",
            "nature_drop",
            "rock_drop",
            "wind_drop",
            "chicken_commando",
            "rallying_totem",
        ] {
            assert!(registry.contains_bean(bean_name), "{bean_name}");
        }
    }
}
