//! Port of `J/game/domain/magic/implement/explode/AbstractExplosionMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Puts the explosion prefab where the cast lands. Registered once per subclass bean; a subclass
/// that overrides `getMaster` uses [`with_master`](Self::with_master).
#[derive(Debug, Clone, Copy)]
pub struct AbstractExplosionMagic {
    prefab_type: PrefabType,
    get_master: fn(Master) -> Master,
}

impl AbstractExplosionMagic {
    pub const fn new(prefab_type: PrefabType) -> Self {
        Self {
            prefab_type,
            get_master: identity_master,
        }
    }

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

impl Magic for AbstractExplosionMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        GameObject::new(
            self.get_master(master),
            self.prefab_type,
            position,
            game_context,
        );
    }

    fn is_explosion_magic(&self) -> bool {
        true
    }
}
