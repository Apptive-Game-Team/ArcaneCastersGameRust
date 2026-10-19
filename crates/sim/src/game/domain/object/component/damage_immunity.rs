//! Port of `J/game/domain/object/component/DamageImmunity.java`.

use crate::game::domain::attack_info::AttackInfo;

/// Asked by Mob before any damage lands, both when a hit arrives through onDamaged and when
/// something (a status effect tick, a fall) calls applyDamage directly. Unlike a
/// [`DamageInterceptor`](super::damage_interceptor::DamageInterceptor) it has no side effect on
/// the component, so it can be asked on every path and any number of times for the same attempt.
pub trait DamageImmunity {
    fn is_immune_to(&self, attack_info: &AttackInfo) -> bool;
}
