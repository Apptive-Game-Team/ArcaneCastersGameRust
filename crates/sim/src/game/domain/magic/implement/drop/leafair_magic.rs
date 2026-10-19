//! Port of `J/game/domain/magic/implement/drop/LeafairMagic.java`.

use super::abstract_drop_magic::AbstractDropMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug)]
pub struct LeafairMagic(AbstractDropMagic);

impl LeafairMagic {
    pub const fn new() -> Self {
        Self(AbstractDropMagic::new(PrefabType::Leafair))
    }
}

impl Default for LeafairMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for LeafairMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.0.run(game_context, master, position);
    }
}
