// Ported from J/game/domain/magic/implement/spawn.
pub mod abstract_spawn_magic;

pub use abstract_spawn_magic::AbstractSpawnMagic;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(_registry: &mut MagicRegistry) {}
