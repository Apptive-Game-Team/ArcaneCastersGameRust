// Ported from J/game/domain/object/prefab/implement/nature.
pub mod bean_prefab_initializer;
pub mod bean_shooter_prefab_initializer;
pub mod giant_vine_prefab_initializer;
pub mod leaf_field_prefab_initializer;
pub mod leaf_slime_prefab_initializer;
pub mod seed_nest_prefab_initializer;
pub mod seed_spirit_prefab_initializer;
pub mod vine_toss_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "bean_prefab",
        Arc::new(bean_prefab_initializer::BeanPrefabInitializer),
    );
    provider.register(
        "bean_shooter_prefab",
        Arc::new(bean_shooter_prefab_initializer::BeanShooterPrefabInitializer),
    );
    provider.register(
        "giant_vine_prefab",
        Arc::new(giant_vine_prefab_initializer::GiantVinePrefabInitializer),
    );
    provider.register(
        "leaf_field_prefab",
        Arc::new(leaf_field_prefab_initializer::LeafFieldPrefabInitializer),
    );
    provider.register(
        "leaf_slime_prefab",
        Arc::new(leaf_slime_prefab_initializer::LeafSlimePrefabInitializer::new()),
    );
    provider.register(
        "seed_nest_prefab",
        Arc::new(seed_nest_prefab_initializer::SeedNestPrefabInitializer),
    );
    provider.register(
        "seed_spirit_prefab",
        Arc::new(seed_spirit_prefab_initializer::SeedSpiritPrefabInitializer),
    );
    provider.register(
        "vine_toss_prefab",
        Arc::new(vine_toss_prefab_initializer::VineTossPrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::effect::receiver::leaf_field_effect_receiver::LeafFieldEffectReceiver;
    use crate::game::domain::object::component::magic::on_start_seed_spirit_evolver::OnStartSeedSpiritEvolver;
    use crate::game::domain::object::component::magic::spawner::Spawner;
    use crate::game::domain::object::component::magic::vine_toss::VineToss;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
    use crate::game::domain::object::component::on_start_attacker::OnStartAttacker;
    use crate::game::domain::object::component::path_spawner::PathSpawner;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::implement::water::test_support::{
        context_with, initialized, value,
    };
    use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;

    const SLIME_ROWS: [&str; 6] = ["mass", "radius", "hp", "speed", "damage", "attack_interval"];

    fn slime_rows(game_object: &'static str) -> Vec<(&'static str, &'static str, f64)> {
        SLIME_ROWS
            .iter()
            .map(|parameter| (game_object, *parameter, 1.0))
            .collect()
    }

    #[test]
    fn giant_vine_snares_evolves_seeds_and_hits_on_start() {
        let context = context_with(&[
            ("giant_vine", "radius", 2.0),
            ("giant_vine", "duration", 6.0),
            ("giant_vine", "damage", 5.0),
        ]);

        let vine = initialized(
            &context,
            &giant_vine_prefab_initializer::GiantVinePrefabInitializer,
            Vector3::ZERO,
        );

        assert_eq!(vine.get_components_to_add_of::<EffectProvider>().len(), 1);
        assert_eq!(
            vine.get_components_to_add_of::<TimedSelfDestroyer>().len(),
            1
        );
        assert_eq!(
            vine.get_components_to_add_of::<OnStartSeedSpiritEvolver>()
                .len(),
            1
        );
        assert_eq!(vine.get_components_to_add_of::<OnStartAttacker>().len(), 1);
        assert!(vine.get_first_circle_collider().unwrap().is_trigger());
        assert!(vine.element_total().contains(&ElementType::Nature));
    }

    #[test]
    fn leaf_field_snares_and_heals() {
        let context = context_with(&[
            ("leaf_field", "radius", 2.5),
            ("leaf_field", "duration", 8.0),
        ]);

        let field = initialized(
            &context,
            &leaf_field_prefab_initializer::LeafFieldPrefabInitializer,
            Vector3::new(1.0, 3.0, 2.0),
        );

        assert_eq!(field.get_position(), Vector3::new(1.0, 0.0, 2.0));
        assert_eq!(field.get_components::<EffectProvider>().len(), 2);
        assert!(field.has_component::<LeafFieldEffectReceiver>());
        assert!(field.has_component::<TimedSelfDestroyer>());
        assert!(field.get_first_circle_collider().unwrap().is_trigger());
        assert!(field.element_total().contains(&ElementType::Nature));
    }

    #[test]
    fn leaf_slime_and_seed_spirit_read_their_own_parameters() {
        let mut rows = slime_rows("leaf_slime");
        rows.extend(slime_rows("seed_spirit"));
        let context = context_with(&rows);
        let leaf = leaf_slime_prefab_initializer::LeafSlimePrefabInitializer::new();
        let seed = seed_spirit_prefab_initializer::SeedSpiritPrefabInitializer;
        // Java passes PrefabType.LeafSlime to the superclass for both beans.
        assert_eq!(leaf.prefab_type(), PrefabType::LeafSlime);
        assert_eq!(seed.prefab_type(), PrefabType::LeafSlime);

        for (initializer, name) in [
            (&leaf as &dyn PrefabInitializer, "leaf_slime"),
            (&seed, "seed_spirit"),
        ] {
            let slime = initialized(&context, initializer, Vector3::ZERO);

            let mob = slime
                .get_component::<Slime>()
                .expect("a Slime is added immediately");
            assert_eq!(mob.mob_base().max_hp(), value(&context, name, "hp") as i32);
            assert_eq!(
                slime
                    .get_first_circle_collider()
                    .unwrap()
                    .as_circle()
                    .unwrap()
                    .get_radius(),
                value(&context, name, "radius") as f32
            );
            assert!(slime.has_component::<PathSpawner>());
            assert!(slime.has_component::<CommonEffectReceiver>());
            assert!(slime.element_total().contains(&ElementType::Nature));
        }
    }

    #[test]
    fn seed_nest_spawns_seed_spirits_until_it_expires() {
        let context = context_with(&[
            ("seed_nest", "radius", 1.0),
            ("seed_nest", "hp", 30.0),
            ("seed_nest", "attack_interval", 3.0),
            ("seed_nest", "duration", 20.0),
        ]);

        let nest = initialized(
            &context,
            &seed_nest_prefab_initializer::SeedNestPrefabInitializer,
            Vector3::ZERO,
        );

        let spawner = nest
            .get_components_to_add_of::<Spawner>()
            .pop()
            .expect("a Spawner is queued");
        assert_eq!(
            spawner.mob_base().max_hp(),
            value(&context, "seed_nest", "hp") as i32
        );
        assert_eq!(
            nest.get_components_to_add_of::<TimedSelfDestroyer>().len(),
            1
        );
        assert_eq!(
            nest.get_components_to_add_of::<CommonEffectReceiver>()
                .len(),
            1
        );
        assert!(!nest.get_first_circle_collider().unwrap().is_trigger());
    }

    #[test]
    fn vine_toss_carries_only_its_shot() {
        let context = context_with(&[]);

        let toss = initialized(
            &context,
            &vine_toss_prefab_initializer::VineTossPrefabInitializer,
            Vector3::ZERO,
        );

        assert!(toss.has_component::<VineToss>());
        assert!(toss.element_total().contains(&ElementType::Nature));
    }

    #[test]
    fn registers_the_six_java_beans() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);

        for prefab_type in [
            PrefabType::GiantVine,
            PrefabType::LeafField,
            PrefabType::LeafSlime,
            PrefabType::SeedNest,
            PrefabType::SeedSpirit,
            PrefabType::VineToss,
        ] {
            assert!(provider.contains(prefab_type), "{prefab_type:?}");
        }
    }
}
