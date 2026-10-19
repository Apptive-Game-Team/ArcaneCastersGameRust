// Ported from J/game/domain/magic/implement/explode.
pub mod abstract_explosion_magic;

pub use abstract_explosion_magic::AbstractExplosionMagic;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(_registry: &mut MagicRegistry) {}
