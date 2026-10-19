//! Port of `J/game/domain/magic/implement/drop/MeteorShowerMagic.java`.

use super::abstract_drop_magic::AbstractDropMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug)]
pub struct MeteorShowerMagic(AbstractDropMagic);

impl MeteorShowerMagic {
    pub const fn new() -> Self {
        Self(AbstractDropMagic::new(PrefabType::MeteorShower))
    }
}

impl Default for MeteorShowerMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for MeteorShowerMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.0.run(game_context, master, position);
    }
}
