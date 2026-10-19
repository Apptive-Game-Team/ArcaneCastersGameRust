//! Port of `J/game/domain/object/component/DamageInterceptor.java`.

use crate::game::domain::attack_info::AttackInfo;

pub trait DamageInterceptor {
    /// True when the hit was absorbed and must not land.
    fn before_damage(&self, attack_info: &AttackInfo) -> bool;
}
