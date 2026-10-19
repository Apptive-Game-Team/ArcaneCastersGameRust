// Ported from J/game/domain/magic.
pub mod element_type;
pub mod elemental_chart;
pub mod implement;
#[allow(clippy::module_inception)]
pub mod magic;
pub mod magic_registry;
pub mod object_summoning_magic;
pub mod parser;

pub use magic::{BoundMagic, Magic};
pub use magic_registry::MagicRegistry;
pub use object_summoning_magic::ObjectSummoningMagic;
