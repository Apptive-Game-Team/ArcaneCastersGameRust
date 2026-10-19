//! Port of `J/game/domain/magic/implement/build/LightningSlimeNestMagic.java`.

use crate::game::domain::magic::implement::build::abstract_summon_magic::AbstractSummonMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component("lightning_slime_nest")`: summons `PrefabType::ElectricSummon`.
#[derive(Debug, Clone, Copy)]
pub struct LightningSlimeNestMagic {
    inner: AbstractSummonMagic,
}

impl LightningSlimeNestMagic {
    pub const fn new() -> Self {
        Self {
            inner: AbstractSummonMagic::new(PrefabType::ElectricSummon),
        }
    }
}

impl Default for LightningSlimeNestMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for LightningSlimeNestMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.inner.run(game_context, master, position);
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(&self.inner)
    }
}
