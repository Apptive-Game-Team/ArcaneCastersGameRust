//! Port of `J/game/domain/object/component/Damageable.java`.

use crate::game::domain::attack_info::AttackInfo;

/// Something that takes damage. Found with `get_component::<dyn Damageable>()`; the
/// component lists it in `component_interfaces!(Damageable)`.
pub trait Damageable {
    fn on_damaged(&self, attack_info: AttackInfo);
    /// Java's `onDamaged(AttackInfo, float delay)` overload.
    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32);
}
