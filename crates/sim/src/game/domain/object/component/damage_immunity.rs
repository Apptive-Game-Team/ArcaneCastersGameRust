//! Port of `J/game/domain/object/component/DamageImmunity.java`.

use crate::game::domain::attack_info::AttackInfo;

/// Asked by Mob before any damage lands, both when a hit arrives through onDamaged and when
/// something (a status effect tick, a fall) calls applyDamage directly. Unlike a
/// [`DamageInterceptor`](super::damage_interceptor::DamageInterceptor) it has no side effect on
/// the component, so it can be asked on every path and any number of times for the same attempt.
pub trait DamageImmunity {
    /// 모든 양수 피해에 면역인 상태. 자동 공격 대상 탐색에도 사용한다.
    fn is_invincible(&self) -> bool {
        false
    }

    fn is_immune_to(&self, attack_info: &AttackInfo) -> bool {
        attack_info.get_damage() > 0 && self.is_invincible()
    }
}
