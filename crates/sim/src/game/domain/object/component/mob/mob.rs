//! Port of `J/game/domain/object/component/mob/Mob.java` — skeleton only.
//!
//! The simulation core needs one method of the abstract `Mob` class (`ZPhysics` applies fall
//! damage through it). The mob track ports the rest of `Mob.java` into this file: its fields
//! (hp, maxHp, speed, ...) on a shared struct, its concrete methods, and `Damageable` and
//! `GaugeComponent` as supertraits. Every concrete mob then lists `Mob` in its
//! `component_interfaces!`, so `get_component::<dyn Mob>()` finds it the way
//! `getComponent(Mob.class)` finds any subclass.

use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::Component;

pub trait Mob: Component {
    fn apply_damage(&self, attack_info: AttackInfo);
}
