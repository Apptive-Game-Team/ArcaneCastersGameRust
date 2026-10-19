// Ported from J/game/domain/object/prefab/implement/wind.
pub mod bomb_sprite_bomb_prefab_initializer;
pub mod bomb_sprite_explosion_prefab_initializer;
pub mod bomb_sprite_prefab_initializer;
pub mod wind_blade_prefab_initializer;
pub mod wind_slime_prefab_initializer;
pub mod wind_spirit_prefab_initializer;
pub mod wind_summon_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "bomb_sprite_bomb_prefab",
        Arc::new(bomb_sprite_bomb_prefab_initializer::BombSpriteBombPrefabInitializer),
    );
    provider.register(
        "bomb_sprite_explosion_prefab",
        Arc::new(bomb_sprite_explosion_prefab_initializer::BombSpriteExplosionPrefabInitializer),
    );
    provider.register(
        "bomb_sprite_prefab",
        Arc::new(bomb_sprite_prefab_initializer::BombSpritePrefabInitializer),
    );
    provider.register(
        "wind_blade_prefab",
        Arc::new(wind_blade_prefab_initializer::WindBladePrefabInitializer),
    );
    provider.register(
        "wind_slime_prefab",
        Arc::new(wind_slime_prefab_initializer::WindSlimePrefabInitializer),
    );
    provider.register(
        "wind_spirit_prefab",
        Arc::new(wind_spirit_prefab_initializer::WindSpiritPrefabInitializer),
    );
    provider.register(
        "wind_summon_prefab",
        Arc::new(wind_summon_prefab_initializer::WindSummonPrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::magic::bomb_sprite_bomb::BombSpriteBomb;
    use crate::game::domain::object::component::magic::spawner::Spawner;
    use crate::game::domain::object::component::magic::wind_blade_shot::WindBladeShot;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
    use crate::game::domain::object::component::mob::statemachine::attacker::bomb_sprite_mob::BombSpriteMob;
    use crate::game::domain::object::component::mob::statemachine::attacker::self_destruct_mob::SelfDestructMob;
    use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::physic::z_physics::ZPhysics;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::implement::water::test_support::{
        context_with, initialized, value,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;

    #[test]
    fn wind_spirit_targets_only_aerial_units() {
        let context = context_with(&[
            ("wind_spirit", "hp", 12.0),
            ("wind_spirit", "mass", 1.0),
            ("wind_spirit", "damage", 3.0),
            ("wind_spirit", "radius", 0.5),
            ("wind_spirit", "speed", 2.0),
            ("wind_spirit", "attack_interval", 1.0),
            ("wind_spirit", "attack_range", 1.5),
        ]);

        let wind_spirit = initialized(
            &context,
            &wind_spirit_prefab_initializer::WindSpiritPrefabInitializer,
            Vector3::ZERO,
        );

        let mob = wind_spirit
            .get_components_to_add_of::<SelfDestructMob>()
            .pop()
            .expect("a SelfDestructMob is queued");
        let mask = mob.as_behavior_mob().get_target_mask();
        assert_eq!(mask, TargetMask::Air.bit());
        assert_ne!(mask & TargetMask::Air.bit(), 0);
        assert_eq!(mask & TargetMask::Ground.bit(), 0);
        assert!(mob.as_behavior_mob().is_vertical_range_ignored());
        assert_eq!(
            mob.mob_base().max_hp(),
            value(&context, "wind_spirit", "hp") as i32
        );
        assert_eq!(wind_spirit.get_components_to_add_of::<ZPhysics>().len(), 1);
        assert_eq!(
            wind_spirit
                .get_components_to_add_of::<CommonEffectReceiver>()
                .len(),
            1
        );
        assert!(wind_spirit.element_total().contains(&ElementType::Wind));
    }

    #[test]
    fn bomb_sprite_is_an_aerial_mob_with_a_bomb_sprite_mob() {
        let context = context_with(&[
            ("bomb_sprite", "mass", 1.0),
            ("bomb_sprite", "radius", 0.5),
            ("bomb_sprite", "hp", 8.0),
            ("bomb_sprite", "speed", 2.0),
            ("bomb_sprite", "attack_interval", 2.0),
            ("bomb_sprite", "attack_range", 4.0),
        ]);

        let sprite = initialized(
            &context,
            &bomb_sprite_prefab_initializer::BombSpritePrefabInitializer,
            Vector3::ZERO,
        );

        let mob = sprite
            .get_components_to_add_of::<BombSpriteMob>()
            .pop()
            .expect("a BombSpriteMob is queued");
        assert_eq!(
            mob.mob_base().max_hp(),
            value(&context, "bomb_sprite", "hp") as i32
        );
        assert_eq!(sprite.get_components_to_add_of::<ZPhysics>().len(), 1);
        assert_eq!(sprite.get_components_to_add_of::<RigidBody>().len(), 1);
        assert!(sprite.element_total().contains(&ElementType::Wind));
    }

    #[test]
    fn bomb_sprite_bomb_and_explosion_are_small_prefabs() {
        let context = context_with(&[
            ("bomb_sprite_bomb", "damage", 5.0),
            ("bomb_sprite_bomb", "speed", 8.0),
            ("bomb_sprite_bomb", "radius", 1.5),
        ]);

        let bomb = initialized(
            &context,
            &bomb_sprite_bomb_prefab_initializer::BombSpriteBombPrefabInitializer,
            Vector3::ZERO,
        );
        let explosion = initialized(
            &context,
            &bomb_sprite_explosion_prefab_initializer::BombSpriteExplosionPrefabInitializer,
            Vector3::ZERO,
        );

        assert_eq!(bomb.get_components_to_add_of::<BombSpriteBomb>().len(), 1);
        assert!(bomb.element_total().contains(&ElementType::Wind));
        assert_eq!(
            explosion
                .get_components_to_add_of::<TimedSelfDestroyer>()
                .len(),
            1
        );
    }

    #[test]
    fn wind_blade_is_a_piercing_trigger_shot() {
        let context = context_with(&[
            ("wind_blade", "radius", 0.6),
            ("wind_blade", "damage", 4.0),
            ("wind_blade", "speed", 7.0),
        ]);

        let blade = initialized(
            &context,
            &wind_blade_prefab_initializer::WindBladePrefabInitializer,
            Vector3::ZERO,
        );

        assert!(blade.has_component::<WindBladeShot>());
        let collider = blade
            .get_first_circle_collider()
            .expect("a circle collider");
        assert!(collider.is_trigger());
        assert_eq!(
            collider.as_circle().unwrap().get_radius(),
            value(&context, "wind_blade", "radius") as f32
        );
    }

    #[test]
    fn wind_slime_is_a_ground_slime() {
        let context = context_with(&[
            ("wind_slime", "mass", 2.0),
            ("wind_slime", "radius", 0.5),
            ("wind_slime", "hp", 9.0),
            ("wind_slime", "speed", 1.5),
            ("wind_slime", "damage", 2.0),
            ("wind_slime", "attack_interval", 1.0),
        ]);

        let slime = initialized(
            &context,
            &wind_slime_prefab_initializer::WindSlimePrefabInitializer,
            Vector3::ZERO,
        );

        let mob = slime
            .get_component::<Slime>()
            .expect("a Slime is added immediately");
        assert_eq!(
            mob.as_behavior_mob().get_target_mask(),
            TargetMask::Ground.bit()
        );
        assert_eq!(
            mob.mob_base().max_hp(),
            value(&context, "wind_slime", "hp") as i32
        );
        assert!(slime.has_component::<CommonEffectReceiver>());
        assert!(slime.element_total().contains(&ElementType::Wind));
    }

    #[test]
    fn wind_summon_spawns_wind_slimes() {
        let context = context_with(&[("wind_summon", "radius", 1.0), ("wind_summon", "hp", 20.0)]);

        let summon = initialized(
            &context,
            &wind_summon_prefab_initializer::WindSummonPrefabInitializer,
            Vector3::ZERO,
        );

        let spawner = summon.get_component::<Spawner>().expect("a Spawner");
        assert_eq!(
            spawner.mob_base().max_hp(),
            value(&context, "wind_summon", "hp") as i32
        );
        assert!(summon.get_first_circle_collider().unwrap().is_trigger());
    }

    #[test]
    fn registers_the_seven_java_beans() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);

        for prefab_type in [
            PrefabType::BombSpriteBomb,
            PrefabType::BombSpriteExplosion,
            PrefabType::BombSprite,
            PrefabType::WindBlade,
            PrefabType::WindSlime,
            PrefabType::WindSpirit,
            PrefabType::WindSummon,
        ] {
            assert!(provider.contains(prefab_type), "{prefab_type:?}");
        }
    }
}
