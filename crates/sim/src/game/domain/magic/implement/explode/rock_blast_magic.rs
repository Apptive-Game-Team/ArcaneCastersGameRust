//! Port of `J/game/domain/magic/implement/explode/RockBlastMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::effect::rock_remnant_size::RockRemnantSize;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::implement::explode::rock_explode_prefab_initializer::RockExplodePrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Blows up every rock remnant in range; a medium remnant leaves a small one behind.
#[derive(Debug, Default)]
pub struct RockBlastMagic;

impl Magic for RockBlastMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let radius = game_context
            .get_parameters()
            .object(GameObjectKey::RockBlast)
            .float_value(ParameterKey::Radius);
        let remnants: Vec<GameObjectRef> = game_context
            .overlap_sphere_all(position, radius)
            .into_iter()
            .filter(|object| object.is_active())
            .filter(|object| RockRemnantSize::from_prefab(object.get_type()).is_some())
            .collect();

        for remnant in remnants {
            let size = RockRemnantSize::from_prefab(remnant.get_type())
                .expect("remnants were filtered by prefab type");
            let explosion_position = remnant.get_position();
            let remnant_master = remnant.get_master();
            remnant.destroy();
            match size {
                RockRemnantSize::Small => GameObject::new_with_prefab_initializer(
                    master,
                    PrefabType::RockExplode,
                    explosion_position,
                    game_context,
                    RockExplodePrefabInitializer::initialize_small_blast,
                ),
                RockRemnantSize::Medium => GameObject::new_with_prefab_initializer(
                    master,
                    PrefabType::RockExplode,
                    explosion_position,
                    game_context,
                    RockExplodePrefabInitializer::initialize_medium_blast,
                ),
            };
            if let Some(prefab_type) = size.blast_remainder_prefab() {
                GameObject::new(
                    remnant_master,
                    prefab_type,
                    explosion_position,
                    game_context,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::game::domain::object::component::magic::explode::Explode;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingObserver, detached,
    };
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::dto::Status;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// Java fixture의 기존 피해량에 이번 마이그레이션의 크기별 반경을 적용한다.
    fn context(medium_blast_radius: Option<f64>) -> Rc<GameContext> {
        let reference = std::env::var("AC_JAVA_REFERENCE").unwrap_or_else(|_| {
            "/home/yunseong/dev/arcane-casters/.worktrees/game/java-reference".into()
        });
        let path =
            PathBuf::from(reference).join("src/test/resources/sql/component_prefab_parameters.sql");
        let mut source = MapParameterSource::new();
        match std::fs::read_to_string(path) {
            Ok(sql) => {
                source.load_fixture_sql(&sql).expect("fixture parses");
            }
            Err(_) => {
                source.insert("rock_blast", "damage", 20.0);
            }
        }
        source.insert("rock_explode", "radius", 1.5);
        source.insert("rock_blast", "radius", 3.0);
        if let Some(radius) = medium_blast_radius {
            source.insert("rock_explode", "medium_blast_radius", radius);
        }
        // The small remnant a medium remnant leaves behind is a mini rock; Java mocked its
        // initializer, the port runs the real one, so it needs rows.
        for (parameter, value) in [
            ("mass", 1.0),
            ("radius", 0.5),
            ("hp", 10.0),
            ("speed", 1.0),
            ("damage", 1.0),
            ("attack_interval", 1.0),
        ] {
            source.insert("mini_rock", parameter, value);
        }
        GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::standard()),
        )
    }

    fn active(context: &GameContext, prefab_type: PrefabType, position: Vector3) -> GameObjectRef {
        let object = detached(context, Master::LeftPlayer, prefab_type, position);
        object.set_status(Status::Idle);
        object
    }

    // J/.../magic/implement/explode/RockBlastMagicTest.java
    #[test]
    fn consumes_every_remnant_and_uses_the_radius_for_each_size() {
        assert_blast_radii(Some(2.0));
    }

    #[test]
    fn uses_the_base_radius_until_the_medium_parameter_is_available() {
        assert_blast_radii(None);
    }

    #[test]
    fn small_and_medium_blasts_use_their_own_damage_values() {
        use crate::game::domain::object::component::test_support::{
            RecordingDamageable, context_with_parameters,
        };
        let context = context_with_parameters(&[
            ("rock_explode", "radius", 1.0),
            ("rock_explode", "damage", 1.0),
            ("rock_blast", "damage", 150.0),
            ("rock_explode", "medium_blast_radius", 1.5),
            ("rock_blast", "medium_blast_damage", 350.0),
        ]);
        context.set_delta_time(0.5);
        for (medium, expected) in [(false, 150), (true, 350)] {
            let object = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::RockExplode,
                Vector3::ZERO,
            );
            if medium {
                RockExplodePrefabInitializer::initialize_medium_blast(&object);
            } else {
                RockExplodePrefabInitializer::initialize_small_blast(&object);
            }
            let victim = detached(
                &context,
                Master::RightPlayer,
                PrefabType::FireSlime,
                Vector3::RIGHT,
            );
            let damageable = RecordingDamageable::new(&victim);
            victim.add_component_immediately(damageable.clone());
            let physics = Rc::new(FixedPhysics::default());
            physics.objects.borrow_mut().push(victim.clone());
            context.set_physics(physics);
            object.update();
            object.update();
            assert_eq!(damageable.hits.borrow()[0].0.damage, expected);
        }
    }

    fn assert_blast_radii(medium_blast_radius: Option<f64>) {
        let context = context(medium_blast_radius);
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));

        let small = active(
            &context,
            PrefabType::RockRemnant,
            Vector3::new(2.0, 0.0, 3.0),
        );
        let medium = active(
            &context,
            PrefabType::MediumRockRemnant,
            Vector3::new(4.0, 0.0, 5.0),
        );
        let unrelated = active(&context, PrefabType::RockGolem, Vector3::new(3.0, 0.0, 4.0));
        let physics = Rc::new(FixedPhysics::default());
        *physics.objects.borrow_mut() = vec![small.clone(), medium.clone(), unrelated.clone()];
        context.set_physics(physics);

        RockBlastMagic.run(&context, Master::RightPlayer, Vector3::new(3.0, 0.0, 4.0));

        let created = observer.created.borrow();
        assert_eq!(created.len(), 3);
        let explosions: Vec<_> = created
            .iter()
            .filter(|object| object.get_type() == PrefabType::RockExplode)
            .collect();
        assert!(
            explosions
                .iter()
                .all(|object| object.get_master() == Master::RightPlayer)
        );
        let positions: Vec<_> = explosions
            .iter()
            .map(|object| object.get_position())
            .collect();
        assert_eq!(
            positions,
            vec![Vector3::new(2.0, 0.0, 3.0), Vector3::new(4.0, 0.0, 5.0)]
        );
        let base_radius = context
            .get_parameters()
            .object(GameObjectKey::RockExplode)
            .float_value(ParameterKey::Radius);
        for (explosion, radius) in explosions.into_iter().zip([
            base_radius,
            medium_blast_radius.map_or(base_radius, |r| r as f32),
        ]) {
            assert_eq!(
                explosion.get_component::<Explode>().unwrap().get_radius(),
                radius
            );
            assert_eq!(explosion.first_circle_radius(true), Some(radius));
        }
        let remainders: Vec<_> = created
            .iter()
            .filter(|object| object.get_type() == PrefabType::RockRemnant)
            .collect();
        assert_eq!(remainders.len(), 1);
        assert_eq!(remainders[0].get_master(), Master::LeftPlayer);
        assert_eq!(remainders[0].get_position(), Vector3::new(4.0, 0.0, 5.0));
        assert!(small.is_destroyed());
        assert!(medium.is_destroyed());
        assert!(!unrelated.is_destroyed());
    }
}
