//! Port of `J/game/domain/magic/implement/build/AbstractSummonMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Summons one `prefab_type` where the cast lands. A subclass that only names its prefab
/// registers `AbstractSummonMagic::new(PrefabType::X)` under its bean name; one that overrides
/// `getMaster` passes [`with_master`](Self::with_master); one that overrides `run` implements
/// [`Magic`] itself and keeps this struct for [`ObjectSummoningMagic`].
#[derive(Debug, Clone, Copy)]
pub struct AbstractSummonMagic {
    prefab_type: PrefabType,
    get_master: fn(Master) -> Master,
}

impl AbstractSummonMagic {
    pub const fn new(prefab_type: PrefabType) -> Self {
        Self {
            prefab_type,
            get_master: identity_master,
        }
    }

    /// A subclass that overrides `getMaster(Master)`.
    pub const fn with_master(prefab_type: PrefabType, get_master: fn(Master) -> Master) -> Self {
        Self {
            prefab_type,
            get_master,
        }
    }

    pub fn get_master(&self, master: Master) -> Master {
        (self.get_master)(master)
    }
}

fn identity_master(master: Master) -> Master {
    master
}

impl Magic for AbstractSummonMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        GameObject::new(
            self.get_master(master),
            self.prefab_type,
            position,
            game_context,
        );
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(self)
    }
}

impl ObjectSummoningMagic for AbstractSummonMagic {
    fn summoned_prefab(&self) -> PrefabType {
        self.prefab_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summons_its_prefab_at_the_cast_position() {
        let context = GameContext::for_test();
        let magic = AbstractSummonMagic::new(PrefabType::GroundTower);

        magic.run(&context, Master::LeftPlayer, Vector3::new(3.0, 0.0, 4.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].get_type(), PrefabType::GroundTower);
        assert_eq!(spawned[0].get_master(), Master::LeftPlayer);
        assert_eq!(spawned[0].get_position(), Vector3::new(3.0, 0.0, 4.0));
        assert_eq!(
            magic.as_object_summoning().unwrap().summoned_prefab(),
            PrefabType::GroundTower
        );
    }
}
