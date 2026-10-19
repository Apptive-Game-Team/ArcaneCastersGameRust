//! Port of `J/game/domain/object/prefab/implement/misc/WallGolemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
use crate::game::domain::object::component::effect::rock_remnant_size::RockRemnantSize;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::rock_golem_mob::RockGolemMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct WallGolemPrefabInitializer;

impl PrefabInitializer for WallGolemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WallGolem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::WallGolem);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(RockGolemMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
        ));
        game_object.set_element(ElementType::Rock);
        game_object.add_component(RockDeathRemnant::with_size(
            game_object,
            RockRemnantSize::Medium,
        ));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::prefab::implement::misc::test_support::{
        context_with, first_component, has_component, initialized,
    };
    use crate::game::domain::parameters::MapParameterSource;

    fn wall_golem_parameters() -> MapParameterSource {
        let mut source = MapParameterSource::new();
        for (parameter, value) in [
            ("hp", 5000.0),
            ("speed", 0.1),
            ("damage", 5.0),
            ("attack_interval", 1.5),
            ("mass", 200.0),
            ("radius", 1.5),
        ] {
            source.insert("wall_golem", parameter, value);
        }
        source
    }

    #[test]
    fn advertises_wall_golem_prefab_type() {
        assert_eq!(
            WallGolemPrefabInitializer.prefab_type(),
            PrefabType::WallGolem
        );
    }

    #[test]
    fn leaves_a_remnant_when_killed_in_combat() {
        let context = context_with(wall_golem_parameters());
        let wall_golem = initialized(&context, &WallGolemPrefabInitializer);

        assert!(has_component::<RockDeathRemnant>(&wall_golem));
    }

    #[test]
    fn is_a_slow_heavily_armored_melee_golem_with_solid_circle_collider() {
        let context = context_with(wall_golem_parameters());
        let wall_golem = initialized(&context, &WallGolemPrefabInitializer);

        let mob = wall_golem
            .get_component::<RockGolemMob>()
            .expect("has a RockGolemMob");
        assert_eq!(mob.get_hp(), 5000);
        assert_eq!(mob.get_max_hp(), 5000);

        let collider = wall_golem
            .get_first_circle_collider()
            .expect("has a circle collider");
        assert_eq!(collider.as_circle().expect("a circle").get_radius(), 1.5);
        assert!(!collider.is_trigger());

        assert!(has_component::<RigidBody>(&wall_golem));
        assert!(has_component::<ZPhysics>(&wall_golem));
        assert!(first_component::<CommonEffectReceiver>(&wall_golem).is_some());
    }
}
