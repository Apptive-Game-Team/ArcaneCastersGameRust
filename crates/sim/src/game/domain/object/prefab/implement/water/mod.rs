// Ported from J/game/domain/object/prefab/implement/water.
pub mod ground_tidal_warhead_prefab_initializer;
pub mod sea_serpent_prefab_initializer;
pub mod tidal_warhead_explosion_prefab_initializer;
pub mod tidal_warhead_prefab_initializer;
pub mod water_field_prefab_initializer;
pub mod water_shot_prefab_initializer;
pub mod water_slime_prefab_initializer;

#[cfg(test)]
pub(crate) mod test_support;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "ground_tidal_warhead_prefab",
        Arc::new(ground_tidal_warhead_prefab_initializer::GroundTidalWarheadPrefabInitializer),
    );
    provider.register(
        "sea_serpent_prefab",
        Arc::new(sea_serpent_prefab_initializer::SeaSerpentPrefabInitializer),
    );
    provider.register(
        "tidal_warhead_explosion_prefab",
        Arc::new(
            tidal_warhead_explosion_prefab_initializer::TidalWarheadExplosionPrefabInitializer,
        ),
    );
    provider.register(
        "tidal_warhead_prefab",
        Arc::new(tidal_warhead_prefab_initializer::TidalWarheadPrefabInitializer),
    );
    provider.register(
        "water_field_prefab",
        Arc::new(water_field_prefab_initializer::WaterFieldPrefabInitializer),
    );
    provider.register(
        "water_shot_prefab",
        Arc::new(water_shot_prefab_initializer::WaterShotPrefabInitializer),
    );
    provider.register(
        "water_slime_prefab",
        Arc::new(water_slime_prefab_initializer::WaterSlimePrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::test_support::{context_with, initialized, value};
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
    use crate::game::domain::object::component::effect::receiver::water_field_effect_receiver::WaterFieldEffectReceiver;
    use crate::game::domain::object::component::magic::shot::Shot;
    use crate::game::domain::object::component::magic::tidal_warhead_projectile::TidalWarheadProjectile;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
    use crate::game::domain::object::component::mob::statemachine::attacker::sea_serpent_mob::SeaSerpentMob;
    use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
    use crate::game::domain::object::component::mob::statemachine::attacker::water_slime_range_attack_mob::WaterSlimeRangeAttackMob;
    use crate::game::domain::object::component::path_spawner::PathSpawner;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;

    #[test]
    fn sea_serpent_attacks_any_target_with_a_beam_and_leaves_a_water_field_trail() {
        let context = context_with(&[
            ("sea_serpent", "mass", 10.0),
            ("sea_serpent", "radius", 1.2),
            ("sea_serpent", "hp", 160.0),
            ("sea_serpent", "speed", 0.55),
            ("sea_serpent", "damage", 16.0),
            ("sea_serpent", "attack_interval", 3.5),
            ("sea_serpent", "attack_range", 7.0),
            ("sea_serpent", "beam_width", 1.0),
        ]);

        let sea_serpent = initialized(
            &context,
            &sea_serpent_prefab_initializer::SeaSerpentPrefabInitializer,
            Vector3::ZERO,
        );

        let mob = sea_serpent
            .get_components_to_add_of::<SeaSerpentMob>()
            .pop()
            .expect("a SeaSerpentMob is queued");
        let behavior = mob.as_behavior_mob();
        assert_eq!(behavior.get_target_mask(), TargetMask::Any.bit());
        assert_eq!(
            behavior.get_attack_range(),
            value(&context, "sea_serpent", "attack_range") as f32
        );
        assert_eq!(
            mob.mob_base().max_hp(),
            value(&context, "sea_serpent", "hp") as i32
        );
        assert_eq!(
            sea_serpent.get_components_to_add_of::<PathSpawner>().len(),
            1
        );
        assert_eq!(sea_serpent.get_components_to_add_of::<RigidBody>().len(), 1);
        let collider = sea_serpent
            .get_first_circle_collider()
            .expect("a circle collider");
        assert_eq!(
            collider.as_circle().unwrap().get_radius(),
            value(&context, "sea_serpent", "radius") as f32
        );
        assert!(!collider.is_trigger());
        assert!(sea_serpent.element_total().contains(&ElementType::Water));
    }

    #[test]
    fn water_slime_throws_projectiles_with_the_aqua_archer_range() {
        let context = context_with(&[
            ("water_slime", "mass", 3.0),
            ("water_slime", "radius", 0.75),
            ("water_slime", "hp", 11.0),
            ("water_slime", "speed", 1.25),
            ("water_slime", "damage", 4.0),
            ("water_slime", "attack_interval", 1.5),
            ("aqua_archer", "attack_range", 6.0),
        ]);

        let water_slime = initialized(
            &context,
            &water_slime_prefab_initializer::WaterSlimePrefabInitializer,
            Vector3::ZERO,
        );

        assert!(!water_slime.has_component::<Slime>());
        let mob = water_slime
            .get_component::<WaterSlimeRangeAttackMob>()
            .expect("a WaterSlimeRangeAttackMob is added immediately");
        let behavior = mob.as_behavior_mob();
        assert_eq!(
            mob.mob_base().max_hp(),
            value(&context, "water_slime", "hp") as i32
        );
        assert_eq!(
            behavior.get_attack_interval().borrow().total(),
            value(&context, "water_slime", "attack_interval") as f32
        );
        assert_eq!(
            behavior.get_attack_range(),
            value(&context, "aqua_archer", "attack_range") as f32
        );
        assert_eq!(behavior.get_target_mask(), TargetMask::Ground.bit());
        assert_eq!(
            water_slime.get_component::<RigidBody>().unwrap().get_mass(),
            value(&context, "water_slime", "mass") as i32
        );
        let collider = water_slime
            .get_first_circle_collider()
            .expect("a circle collider");
        assert_eq!(
            collider.as_circle().unwrap().get_radius(),
            value(&context, "water_slime", "radius") as f32
        );
        assert!(!collider.is_trigger());
        assert!(water_slime.has_component::<PathSpawner>());
    }

    #[test]
    fn tidal_warheads_share_one_body_under_two_prefab_types() {
        let context = context_with(&[
            ("tidal_warhead", "damage", 9.0),
            ("tidal_warhead", "speed", 5.0),
            ("tidal_warhead", "radius", 2.0),
        ]);
        let initializers: [&dyn PrefabInitializer; 2] = [
            &tidal_warhead_prefab_initializer::TidalWarheadPrefabInitializer,
            &ground_tidal_warhead_prefab_initializer::GroundTidalWarheadPrefabInitializer,
        ];
        assert_eq!(initializers[0].prefab_type(), PrefabType::TidalWarhead);
        assert_eq!(
            initializers[1].prefab_type(),
            PrefabType::GroundTidalWarhead
        );

        for initializer in initializers {
            let warhead = initialized(&context, initializer, Vector3::ZERO);

            assert_eq!(
                warhead
                    .get_components_to_add_of::<TidalWarheadProjectile>()
                    .len(),
                1
            );
            let collider = warhead
                .get_first_circle_collider()
                .expect("a circle collider");
            assert_eq!(collider.as_circle().unwrap().get_radius(), 0.25);
            assert!(collider.is_trigger());
            assert!(warhead.element_total().contains(&ElementType::Water));
        }
    }

    #[test]
    fn warhead_explosion_is_a_timed_presentation() {
        let context = context_with(&[]);

        let explosion = initialized(
            &context,
            &tidal_warhead_explosion_prefab_initializer::TidalWarheadExplosionPrefabInitializer,
            Vector3::ZERO,
        );

        assert_eq!(
            explosion
                .get_components_to_add_of::<TimedSelfDestroyer>()
                .len(),
            1
        );
    }

    #[test]
    fn water_field_is_grounded_wets_and_expires() {
        let context = context_with(&[
            ("water_field", "radius", 2.5),
            ("water_field", "duration", 8.0),
        ]);

        let field = initialized(
            &context,
            &water_field_prefab_initializer::WaterFieldPrefabInitializer,
            Vector3::new(1.0, 3.0, 2.0),
        );

        assert_eq!(field.get_position(), Vector3::new(1.0, 0.0, 2.0));
        let collider = field
            .get_first_circle_collider()
            .expect("a circle collider");
        assert_eq!(
            collider.as_circle().unwrap().get_radius(),
            value(&context, "water_field", "radius") as f32
        );
        assert!(collider.is_trigger());
        assert!(field.has_component::<EffectProvider>());
        assert!(field.has_component::<WaterFieldEffectReceiver>());
        assert!(field.has_component::<TimedSelfDestroyer>());
        assert!(field.element_total().contains(&ElementType::Water));
    }

    #[test]
    fn water_shot_wets_what_it_hits() {
        let context = context_with(&[
            ("water_shot", "radius", 0.4),
            ("water_shot", "damage", 3.0),
            ("water_shot", "speed", 6.0),
        ]);

        let shot = initialized(
            &context,
            &water_shot_prefab_initializer::WaterShotPrefabInitializer,
            Vector3::ZERO,
        );

        assert!(shot.has_component::<EffectProvider>());
        assert!(shot.has_component::<Shot>());
        let collider = shot.get_first_circle_collider().expect("a circle collider");
        assert!(collider.is_trigger());
        assert!(shot.element_total().contains(&ElementType::Water));
    }

    #[test]
    fn registers_the_seven_java_beans() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);

        for prefab_type in [
            PrefabType::GroundTidalWarhead,
            PrefabType::SeaSerpent,
            PrefabType::TidalWarheadExplosion,
            PrefabType::TidalWarhead,
            PrefabType::WaterField,
            PrefabType::WaterShot,
            PrefabType::WaterSlime,
        ] {
            assert!(provider.contains(prefab_type), "{prefab_type:?}");
        }
    }
}
