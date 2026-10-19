//! Port of `J/game/domain/magic/implement/drop/ChickenCommandoMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Default)]
pub struct ChickenCommandoMagic;

impl Magic for ChickenCommandoMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let spawn_height = game_context
            .get_parameters()
            .object(GameObjectKey::ChickenCommando)
            .float_value(ParameterKey::SpawnHeight);
        let spawn_position = Vector3::new(position.x, spawn_height, position.z);
        GameObject::new(
            master,
            PrefabType::ChickenCommando,
            spawn_position,
            game_context,
        );
    }
}
