//! Port of `J/game/domain/magic/implement/build/CannonMagic.java`.

use crate::game::domain::magic::implement::build::abstract_summon_magic::AbstractSummonMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component("cannon")`: summons `PrefabType::GroundCannon`.
#[derive(Debug, Clone, Copy)]
pub struct CannonMagic {
    inner: AbstractSummonMagic,
}

impl CannonMagic {
    pub const fn new() -> Self {
        Self {
            inner: AbstractSummonMagic::new(PrefabType::GroundCannon),
        }
    }
}

impl Default for CannonMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for CannonMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        // Grounded: a cast at height lands on the floor.
        let grounded_position = Vector3::new(position.get_x(), 0.0, position.get_z());
        GameObject::new(
            self.inner.get_master(master),
            PrefabType::GroundCannon,
            grounded_position,
            game_context,
        );
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(&self.inner)
    }
}
