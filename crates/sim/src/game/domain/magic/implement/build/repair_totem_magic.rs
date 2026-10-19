//! Port of `J/game/domain/magic/implement/build/RepairTotemMagic.java`.

use crate::game::domain::magic::implement::build::abstract_summon_magic::AbstractSummonMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component("repair_totem")`: summons `PrefabType::RepairTotem`.
#[derive(Debug, Clone, Copy)]
pub struct RepairTotemMagic {
    inner: AbstractSummonMagic,
}

impl RepairTotemMagic {
    pub const fn new() -> Self {
        Self {
            inner: AbstractSummonMagic::new(PrefabType::RepairTotem),
        }
    }
}

impl Default for RepairTotemMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for RepairTotemMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.inner.run(game_context, master, position);
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(&self.inner)
    }
}
