//! Port of `J/game/domain/magic/implement/shoot/ChainLightningMagic.java`.

use super::abstract_shot_magic::AbstractShotMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Default)]
pub struct ChainLightningMagic;

impl ChainLightningMagic {
    const SHOT: AbstractShotMagic = AbstractShotMagic::new(PrefabType::ChainLightning);
}

impl Magic for ChainLightningMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        Self::SHOT.run(game_context, master, position);
    }

    fn run_with_origin(
        &self,
        game_context: &GameContext,
        master: Master,
        cast_origin: Option<Vector3>,
        position: Vector3,
    ) {
        Self::SHOT.run_with_origin(game_context, master, cast_origin, position);
    }
}
