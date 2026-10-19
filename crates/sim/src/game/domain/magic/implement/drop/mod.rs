// Ported from J/game/domain/magic/implement/drop.
pub mod abstract_drop_magic;

pub use abstract_drop_magic::AbstractDropMagic;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(_registry: &mut MagicRegistry) {}
