//! Port of `J/game/domain/magic/implement/explode/MagmaExplosionMagic.java`.

use super::abstract_explosion_magic::AbstractExplosionMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug)]
pub struct MagmaExplosionMagic(AbstractExplosionMagic);

impl MagmaExplosionMagic {
    pub const fn new() -> Self {
        Self(AbstractExplosionMagic::new(PrefabType::MagmaExplosion))
    }
}

impl Default for MagmaExplosionMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for MagmaExplosionMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.0.run(game_context, master, position);
    }

    fn is_explosion_magic(&self) -> bool {
        self.0.is_explosion_magic()
    }
}
