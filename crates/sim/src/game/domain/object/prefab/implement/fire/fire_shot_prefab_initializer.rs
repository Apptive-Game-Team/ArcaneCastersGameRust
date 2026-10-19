//! Port of `J/game/domain/object/prefab/implement/fire/FireShotPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::shot::Shot;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::dto::effect::Effect;

use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct FireShotPrefabInitializer;

impl PrefabInitializer for FireShotPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireShot
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::FireShot);
        game_object.add_collider(CircleCollider::new(
            game_object,
            shoot_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Burn));
        game_object.add_component_immediately(Shot::new(
            game_object,
            shoot_parameters.int_value(ParameterKey::Damage),
            shoot_parameters.float_value(ParameterKey::Speed),
        ));
    }
}
