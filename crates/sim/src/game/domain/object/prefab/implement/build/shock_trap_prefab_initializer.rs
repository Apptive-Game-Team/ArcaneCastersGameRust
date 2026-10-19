//! Port of `J/game/domain/object/prefab/implement/build/ShockTrapPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::building_effect_receiver::BuildingEffectReceiver;
use crate::game::domain::object::component::magic::shock_trap_detector::ShockTrapDetector;
use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct ShockTrapPrefabInitializer;

impl PrefabInitializer for ShockTrapPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ShockTrap
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::ShockTrap);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(DummyMob::new(game_object, p.int_value(ParameterKey::Hp)));
        game_object.add_component(ShockTrapDetector::new(
            game_object,
            p.float_value(ParameterKey::EffectRadius),
            p.float_value(ParameterKey::TriggerDelay),
            p.float_value(ParameterKey::StunDuration),
        ));
        game_object.add_component(BuildingEffectReceiver::new(game_object));
        game_object.set_element(ElementType::Lightning);
    }
}
