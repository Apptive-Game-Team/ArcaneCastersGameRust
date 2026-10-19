//! Bridge for the `Mob` methods the PVE engine reads. No Java file maps here.
//!
//! `PveScenarioInstaller.findHealthMob` and `PveScriptSystem` call `Mob.getHp`, `getMaxHp` and
//! `overrideMaxHp`, and tell a `Spawner` and a `PveObjectiveTarget` apart with `instanceof`. The
//! `Mob` trait in `component/mob/mob.rs` is still a skeleton owned by the components track, so the
//! PVE engine reads a mob through this trait instead. When `Mob` is complete, implement
//! `PveHealthMob` for it once (or replace this trait by `Mob`) and list `PveHealthMob` in the
//! `component_interfaces!` of every concrete mob. A `Spawner` lists it too and answers
//! `is_spawner() == true`; `PVEBossMob` answers `is_objective_target() == true`.

use crate::game::domain::object::component::component::Component;

pub trait PveHealthMob: Component {
    fn get_hp(&self) -> i32;
    fn get_max_hp(&self) -> i32;
    /// `Mob.overrideMaxHp`: ignores a value <= 0, otherwise sets max hp and hp to it and calls
    /// `gameObject.applyUpdate()`.
    fn override_max_hp(&self, new_max_hp: i32);
    /// `mob instanceof PveObjectiveTarget`.
    fn is_objective_target(&self) -> bool {
        false
    }
    /// `mob instanceof Spawner`.
    fn is_spawner(&self) -> bool {
        false
    }
}
