//! Port of `J/game/service/system/GameObjectAddRemoteSystem.java`.

use super::game_system::GameSystem;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Default)]
pub struct GameObjectAddRemoteSystem;

impl GameSystem for GameObjectAddRemoteSystem {
    fn update(&mut self, game_context: &GameContext) {
        let session_data = game_context.get_game_session_data();

        // Apply Destroyed GameObject
        session_data
            .game_objects()
            .borrow_mut()
            .retain(|game_object| !game_object.is_destroyed());

        // Apply Added and Removed Component. A component's start or onDestroy may spawn objects,
        // so the list is walked over a snapshot.
        for game_object in session_data.game_objects_snapshot() {
            game_object.flush_components();
        }

        // Apply Created GameObject
        let created = session_data.take_game_objects_to_add();
        session_data.game_objects().borrow_mut().extend(created);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn moves_created_objects_in_and_destroyed_objects_out() {
        let context = GameContext::for_test();
        let first = context.spawn(Master::LeftPlayer, PrefabType::FireSlime, Vector3::ZERO);
        let second = context.spawn(Master::LeftPlayer, PrefabType::FireSlime, Vector3::ZERO);
        let mut system = GameObjectAddRemoteSystem;

        system.update(&context);
        assert_eq!(context.get_game_objects().len(), 2);

        first.destroy();
        system.update(&context);

        let remaining = context.get_game_objects();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].get_id(), second.get_id());
    }
}
