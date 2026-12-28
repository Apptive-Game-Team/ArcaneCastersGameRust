//! Port of `J/game/domain/object/component/mob/detector/TargetRelation.java`.

use crate::game::domain::object::component::damage_immunity::DamageImmunity;
use crate::game::domain::object::component::effect::statuseffect::frenzy_status_effect::FrenzyStatusEffect;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;

pub fn can_attack(self_object: &GameObject, target: &GameObject) -> bool {
    if std::ptr::eq(target, self_object) {
        return false;
    }

    // a dying object is already lost, so nobody wastes attacks on it
    if target.is_dying() {
        return false;
    }

    FrenzyStatusEffect::is_active_on(self_object) || target.get_master() != self_object.get_master()
}

/// 자동 공격 대상에서만 무적을 제외한다. 이미 발사된 투사체와 광역 피해 판정은 유지한다.
pub fn can_target(self_object: &GameObject, target: &GameObject) -> bool {
    can_attack(self_object, target)
        && !target
            .get_components::<dyn DamageImmunity>()
            .iter()
            .any(|immunity| immunity.is_invincible())
}

/// Use base movement speed so a temporarily immobilized unit still counts as a unit.
pub fn is_unit(target: &GameObject) -> bool {
    target
        .get_component::<dyn Mob>()
        .is_some_and(|mob| mob.get_speed().borrow().original_stat() > 0.0)
}
