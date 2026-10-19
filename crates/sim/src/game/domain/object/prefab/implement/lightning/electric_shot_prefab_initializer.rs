//! Port of `J/game/domain/object/prefab/implement/lightning/ElectricShotPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::ally_overcharge_provider::AllyOverchargeProvider;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::shot::Shot;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct ElectricShotPrefabInitializer;

impl PrefabInitializer for ElectricShotPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricShot
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::ElectricShot);
        game_object.add_collider(CircleCollider::new(
            game_object,
            shoot_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Shock));
        game_object.add_component_immediately(AllyOverchargeProvider::new(game_object));
        game_object.add_component_immediately(Shot::new(
            game_object,
            shoot_parameters.int_value(ParameterKey::Damage),
            shoot_parameters.float_value(ParameterKey::Speed),
        ));
    }
}
