//! Port of `J/game/domain/object/prefab/implement/explode/ShockOverloadPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::shock_overload_explosion::ShockOverloadExplosion;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct ShockOverloadPrefabInitializer;

impl PrefabInitializer for ShockOverloadPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ShockOverload
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context
            .get_parameters()
            .object(GameObjectKey::ShockOverload);
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(ShockOverloadExplosion::new(
            game_object,
            parameters.int_value(ParameterKey::Damage),
            parameters.float_value(ParameterKey::Radius),
        ));
    }
}
