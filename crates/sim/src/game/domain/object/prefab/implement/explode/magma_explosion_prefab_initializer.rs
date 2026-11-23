//! Port of `J/game/domain/object/prefab/implement/explode/MagmaExplosionPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::magma_eruption::MagmaEruption;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct MagmaExplosionPrefabInitializer;

impl PrefabInitializer for MagmaExplosionPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MagmaExplosion
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context
            .get_parameters()
            .object(GameObjectKey::MagmaExplosion);
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(MagmaEruption::new(
            game_object,
            parameters.int_value(ParameterKey::Damage),
            parameters.float_value(ParameterKey::Radius),
            context.get_parameters().get_value_or_default(
                GameObjectKey::MagmaExplosion,
                "trigger_delay",
                3.0,
            ) as f32,
        ));
    }
}
