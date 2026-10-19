//! Port of `J/game/domain/object/prefab/implement/explode/RazorGalePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::razor_gale::RazorGale;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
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
        game_object.add_component(RazorGale::new(
            game_object,
            parameters.int_value(ParameterKey::Damage),
            radius,
            parameters.float_value(ParameterKey::AttackInterval),
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            parameters.float_value(ParameterKey::Duration),
        ));
    }
}
