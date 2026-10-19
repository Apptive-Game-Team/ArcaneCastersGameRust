//! Port of `J/game/domain/magic/implement/drop/LightningDropMagic.java`.

use super::abstract_drop_magic::AbstractDropMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug)]
pub struct LightningDropMagic(AbstractDropMagic);

impl LightningDropMagic {
    pub const fn new() -> Self {
        Self(AbstractDropMagic::with_initial_height(
            PrefabType::LightningCloud,
            0.0,
        ))
    }
}

impl Default for LightningDropMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for LightningDropMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.0.run(game_context, master, position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // J/.../magic/implement/drop/LightningDropMagicTest.java
    #[test]
    fn spawns_storm_cloud_at_ground_height() {
        let context = GameContext::for_test();

        LightningDropMagic::new().run(&context, Master::LeftPlayer, Vector3::new(4.0, 7.0, 6.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].get_type(), PrefabType::LightningCloud);
        assert_eq!(spawned[0].get_position(), Vector3::new(4.0, 0.0, 6.0));
    }
}
