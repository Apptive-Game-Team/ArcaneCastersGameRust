//! Port of `J/game/domain/object/component/CombatDeathListener.java`.

/// A component that reacts when its object dies in combat. `Mob.applyDamage` calls it; list the
/// trait in `component_interfaces!` so `get_components::<dyn CombatDeathListener>()` finds it.
pub trait CombatDeathListener {
    fn on_combat_death(&self);
}
