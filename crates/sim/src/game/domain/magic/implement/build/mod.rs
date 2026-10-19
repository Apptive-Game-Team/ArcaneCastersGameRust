// Ported from J/game/domain/magic/implement/build.
pub mod abstract_summon_magic;

pub use abstract_summon_magic::AbstractSummonMagic;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(_registry: &mut MagicRegistry) {}
