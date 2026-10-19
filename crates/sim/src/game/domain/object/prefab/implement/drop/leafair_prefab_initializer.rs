//! Port of `J/game/domain/object/prefab/implement/drop/LeafairPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::leafair::Leafair;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct LeafairPrefabInitializer;

impl PrefabInitializer for LeafairPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Leafair
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let drop_parameters = context.get_parameters().object(GameObjectKey::LeafDrop);
        let radius = drop_parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Nature);
        let amount = drop_parameters.int_value(ParameterKey::Damage);
        game_object.add_component(Leafair::new(game_object, amount, amount, radius));
    }
}
