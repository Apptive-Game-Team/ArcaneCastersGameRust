//! Port of `J/game/domain/object/prefab/implement/wind/BombSpriteBombPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::bomb_sprite_bomb::BombSpriteBomb;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct BombSpriteBombPrefabInitializer;

impl PrefabInitializer for BombSpriteBombPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::BombSpriteBomb
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let bomb_parameters = context
            .get_parameters()
            .object(GameObjectKey::BombSpriteBomb);

        game_object.set_element(ElementType::Wind);
        game_object.add_component(BombSpriteBomb::new(
            game_object,
            bomb_parameters.int_value(ParameterKey::Damage),
            bomb_parameters.float_value(ParameterKey::Speed),
            bomb_parameters.float_value(ParameterKey::Radius),
        ));
    }
}
