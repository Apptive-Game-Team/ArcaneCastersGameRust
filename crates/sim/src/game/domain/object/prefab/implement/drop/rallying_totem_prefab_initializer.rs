//! Port of `J/game/domain/object/prefab/implement/build/RallyingTotemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::item::Item;
use crate::game::domain::object::component::magic::rallying_totem::RallyingTotem;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct RallyingTotemPrefabInitializer;

impl PrefabInitializer for RallyingTotemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RallyingTotem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::RallyingTotem);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.add_component(Item::new(game_object));
        game_object.set_element(ElementType::Fire);
        game_object.add_component(RallyingTotem::new(
            game_object,
            p.float_value(ParameterKey::Duration),
            p.float_value(ParameterKey::Radius),
            p.float_value(ParameterKey::BuffDuration),
            p.float_value(ParameterKey::EffectRadius),
        ));
    }
}
