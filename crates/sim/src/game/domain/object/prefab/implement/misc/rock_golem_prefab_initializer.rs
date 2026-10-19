//! Port of `J/game/domain/object/prefab/implement/misc/RockGolemPrefabInitializer.java`.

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
pub struct RockGolemPrefabInitializer;

impl PrefabInitializer for RockGolemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RockGolem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::RockGolem);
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
            RockRemnantSize::Small,
        ));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
