//! Port of `J/game/domain/object/prefab/implement/subprefab/MeteorDropPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::drop::Drop;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct MeteorDropPrefabInitializer;

impl PrefabInitializer for MeteorDropPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MeteorDrop
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::MeteorDrop);
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component_immediately(Drop::with_fall_speed(
            game_object,
            parameters.int_value(ParameterKey::Damage),
            16.0,
        ));
    }
}
