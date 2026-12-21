//! Traits that let the effect components reach the mob classes without the mob track's code
//! (no Java counterpart: Java calls the concrete classes directly).
//!
//! Each trait is the exact slice of a Java mob class that a status effect or a receiver uses.
//! The mob track implements them on its components and lists them in `component_interfaces!`;
//! until a mob does, the effects treat it as an object without that class.

use std::cell::RefCell;

use crate::game::domain::stat::Stat;

/// `Mob.getSpeed()`.
pub trait SpeedHolder {
    fn get_speed(&self) -> &RefCell<Stat>;
}

/// The part of `BehaviorMob` that stun-like effects drive: `setStun`, `setIdle` and
/// `getAttackInterval`.
pub trait StunnableBehavior {
    fn set_stun(&self, duration: f32);
    fn set_idle(&self);
    fn get_attack_interval(&self) -> &RefCell<Stat>;
}

/// Marker for `PlayerHealthComponent` (`TargetCategory.PLAYER`, and not controllable by Frenzy).
pub trait PlayerHealth {}

/// Marker for the mob classes a Frenzy never takes over: `Cannon`, `ManaWellMob`, `PVEBossMob`,
/// `HealingTotem` and `Turret` (and `PlayerHealthComponent`, which also lists [`PlayerHealth`]).
pub trait FrenzyImmune {}

/// The part of `Shot` the knockback provider reads.
pub trait DirectionalShot {
    /// `Shot.getDirection()`; `None` while Java's field is still null.
    fn get_direction(&self) -> Option<crate::game::domain::object::vector3::Vector3>;
}

/// The part of `Explode` the knockback provider reads.
pub trait AreaExplode {
    fn get_radius(&self) -> f32;
}
