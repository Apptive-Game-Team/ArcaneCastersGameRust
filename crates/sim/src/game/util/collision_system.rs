//! Port of `J/game/util/CollisionSystem.java`.

use crate::game::domain::object::game_object::GameObjectRef;

pub trait CollisionSystem {
    fn check_and_handle_collisions(&mut self, game_objects: &[GameObjectRef]);
}
