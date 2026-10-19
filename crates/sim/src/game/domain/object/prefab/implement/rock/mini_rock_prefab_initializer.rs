//! Port of `J/game/domain/object/prefab/implement/rock/MiniRockPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct MiniRockPrefabInitializer;

impl PrefabInitializer for MiniRockPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MiniRock
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let slime_parameters = context.get_parameters().object(GameObjectKey::MiniRock);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            slime_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(Slime::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Hp),
            slime_parameters.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            slime_parameters.int_value(ParameterKey::Damage),
            slime_parameters.float_value(ParameterKey::AttackInterval),
        ));
        game_object.set_element(ElementType::Rock);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::implement::fire::test_support::{
        context_with, detached, has_any,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::service::game_context::GameContext;
    use std::rc::Rc;

    /// Java's mocked parameters answer 0 for every row the test does not set.
    fn mini_rock_parameters(hp: f64, radius: f64) -> MapParameterSource {
        let mut source = MapParameterSource::new();
        for parameter in ["mass", "speed", "damage", "attack_interval"] {
            source = source.with("mini_rock", parameter, 0.0);
        }
        source
            .with("mini_rock", "hp", hp)
            .with("mini_rock", "radius", radius)
    }

    fn initialized_mini_rock(source: MapParameterSource) -> (Rc<GameContext>, GameObjectRef) {
        let context = context_with(source);
        let mini_rock = detached(&context, PrefabType::MiniRock, Vector3::ZERO);
        MiniRockPrefabInitializer.initialize(&mini_rock);
        (context, mini_rock)
    }

    #[test]
    fn advertises_mini_rock_prefab_type() {
        assert_eq!(
            MiniRockPrefabInitializer.prefab_type(),
            PrefabType::MiniRock
        );
    }

    #[test]
    fn does_not_leave_a_remnant_because_it_is_small() {
        let (_context, mini_rock) = initialized_mini_rock(mini_rock_parameters(0.0, 0.0));

        assert!(!has_any::<RockDeathRemnant>(&mini_rock));
    }

    #[test]
    fn remains_hp_based_slime_with_solid_circle_collider() {
        let (_context, mini_rock) = initialized_mini_rock(mini_rock_parameters(17.0, 0.75));

        let slime = mini_rock.get_component::<dyn Mob>().expect("slime");
        assert_eq!(slime.get_hp(), 17);
        assert_eq!(slime.get_max_hp(), 17);
        let collider = mini_rock.get_first_circle_collider().expect("collider");
        assert_eq!(collider.as_circle().expect("circle").get_radius(), 0.75);
        assert!(!collider.is_trigger());
        assert!(!has_any::<TimedSelfDestroyer>(&mini_rock));
    }
}
