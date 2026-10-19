//! Port of `J/game/domain/magic/implement/build/twocard/BubbleGeneratorMagic.java`.

use crate::game::domain::magic::implement::build::abstract_summon_magic::AbstractSummonMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component("bubble_generator")`: summons `PrefabType::BubbleGenerator`.
#[derive(Debug, Clone, Copy)]
pub struct BubbleGeneratorMagic {
    inner: AbstractSummonMagic,
}

impl BubbleGeneratorMagic {
    pub const fn new() -> Self {
        Self {
            inner: AbstractSummonMagic::new(PrefabType::BubbleGenerator),
        }
    }
}

impl Default for BubbleGeneratorMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for BubbleGeneratorMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.inner.run(game_context, master, position);
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(&self.inner)
    }
}
