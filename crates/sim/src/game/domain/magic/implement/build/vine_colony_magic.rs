//! Port of `J/game/domain/magic/implement/build/VineColonyMagic.java`.

use crate::game::domain::magic::implement::build::abstract_summon_magic::AbstractSummonMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component("vine_colony")`: summons `PrefabType::VineColony`.
#[derive(Debug, Clone, Copy)]
pub struct VineColonyMagic {
    inner: AbstractSummonMagic,
}

impl VineColonyMagic {
    pub const fn new() -> Self {
        Self {
            inner: AbstractSummonMagic::new(PrefabType::VineColony),
        }
    }
}

impl Default for VineColonyMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for VineColonyMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.inner.run(game_context, master, position);
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(&self.inner)
    }
}
