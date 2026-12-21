//! Port of `J/game/domain/object/prefab/implement/build/DragonTowerPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::magic::flame_launcher::FlameLauncher;
use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use crate::game::domain::object::component::physic::cylinder_collider::CylinderCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct DragonTowerPrefabInitializer;

impl PrefabInitializer for DragonTowerPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::DragonTower
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::DragonTower);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_collider(CylinderCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            3.0,
            false,
        ));
        game_object.add_component(DummyMob::new(game_object, p.int_value(ParameterKey::Hp)));
        game_object.add_component_immediately(FlameLauncher::new(
            game_object,
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
