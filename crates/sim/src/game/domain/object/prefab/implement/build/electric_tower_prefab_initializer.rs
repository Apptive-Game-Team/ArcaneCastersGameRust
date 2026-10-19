//! Port of `J/game/domain/object/prefab/implement/build/ElectricTowerPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::building_effect_receiver::BuildingEffectReceiver;
use crate::game::domain::object::component::mob::simple::lightning_tower_mob::LightningTowerMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct ElectricTowerPrefabInitializer;

impl PrefabInitializer for ElectricTowerPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricTower
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::ElectricTower);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(LightningTowerMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.int_value(ParameterKey::Damage),
            p.int_value(ParameterKey::ChainDamage),
            p.int_value(ParameterKey::ChainCount),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            p.float_value(ParameterKey::ChainRadius),
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(BuildingEffectReceiver::new(game_object));
    }
}
