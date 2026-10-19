//! Port of `J/game/domain/object/prefab/implement/drop/FrenzyTotemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::frenzy_totem::FrenzyTotem;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct FrenzyTotemPrefabInitializer;

impl PrefabInitializer for FrenzyTotemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FrenzyTotem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let frenzy_totem_parameters = context.get_parameters().object(GameObjectKey::FrenzyTotem);
        game_object.add_collider(CircleCollider::new(
            game_object,
            frenzy_totem_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::None);
        game_object.add_component_immediately(FrenzyTotem::new(
            game_object,
            frenzy_totem_parameters.float_value(ParameterKey::Speed),
            frenzy_totem_parameters.float_value(ParameterKey::AttackRange),
            frenzy_totem_parameters.float_value(ParameterKey::BuffDuration),
        ));
    }
}
