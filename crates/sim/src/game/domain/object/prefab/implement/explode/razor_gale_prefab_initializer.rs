//! Port of `J/game/domain/object/prefab/implement/explode/RazorGalePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::damage_field::DamageField;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct RazorGalePrefabInitializer;

impl PrefabInitializer for RazorGalePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RazorGale
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::RazorGale);
        let radius = parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Wind);
        game_object.add_component(DamageField::new(
            game_object,
            radius,
            parameters.int_value(ParameterKey::Damage),
            context.get_parameters().get_value_or_default(
                GameObjectKey::RazorGale,
                ParameterKey::AttackInterval,
                1.0,
            ),
            parameters.float_value(ParameterKey::Duration),
            0.0,
            true,
        ));
    }
}
