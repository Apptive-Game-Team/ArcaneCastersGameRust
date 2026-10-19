// Ported from J/game/domain/object/component.
#[allow(clippy::module_inception)]
pub mod component;
pub mod damageable;
pub mod mob;
pub mod physic;

pub use component::{Component, ComponentBase};
