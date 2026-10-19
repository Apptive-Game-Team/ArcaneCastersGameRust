//! Port of `J/game/domain/object/component/mob/detector/TargetRelation.java`.

use crate::game::domain::object::component::effect::statuseffect::frenzy_status_effect::FrenzyStatusEffect;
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
