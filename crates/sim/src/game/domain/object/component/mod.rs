// Ported from J/game/domain/object/component.
pub mod build;
pub mod combat_death_listener;
#[allow(clippy::module_inception)]
pub mod component;
pub mod damage_immunity;
pub mod damage_interceptor;
pub mod damageable;
pub mod distance_self_destroyer;
pub mod effect;
pub mod gauge_component;
pub mod interval_attacker;
pub mod item;
pub mod magic;
pub mod mob;
pub mod mob_status_hooks;
pub mod on_start_attacker;
pub mod path_spawner;
pub mod physic;
pub mod player_status_setter;
pub mod pulled_to_point;
pub mod random_area_spawner;
#[cfg(test)]
pub(crate) mod test_support;
pub mod timed_self_destroyer;

pub use component::{Component, ComponentBase};
