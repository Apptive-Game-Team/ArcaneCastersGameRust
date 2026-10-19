//! Port of `J/game/domain/magic/implement/drop/AbstractDropMagic.java`.

use crate::game::config::game_config::DROP_MAGIC_INITIAL_HEIGHT;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Drops the prefab from `initial_height` above the cast position.
#[derive(Debug, Clone, Copy)]
pub struct AbstractDropMagic {
    prefab_type: PrefabType,
    initial_height: f32,
}

impl AbstractDropMagic {
    pub const fn new(prefab_type: PrefabType) -> Self {
        Self::with_initial_height(prefab_type, DROP_MAGIC_INITIAL_HEIGHT)
    }

    pub const fn with_initial_height(prefab_type: PrefabType, initial_height: f32) -> Self {
        Self {
            prefab_type,
            initial_height,
        }
    }
}

impl Magic for AbstractDropMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let mut vector3 = position;
        vector3.set_y(self.initial_height);

        GameObject::new(master, self.prefab_type, vector3, game_context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_from_the_initial_height() {
        let context = GameContext::for_test();
        AbstractDropMagic::new(PrefabType::MeteorShower).run(
            &context,
            Master::RightPlayer,
            Vector3::new(2.0, 0.0, 3.0),
        );
        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(
            spawned[0].get_position(),
            Vector3::new(2.0, DROP_MAGIC_INITIAL_HEIGHT, 3.0)
        );
    }
}
