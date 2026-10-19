// Ported from J/game/domain/magic/implement. Each family module registers its magics under their
// Java bean names; the abstract families are structs a concrete magic is registered as (or wraps
// when it overrides `run`).
pub mod build;
pub mod drop;
pub mod explode;
pub mod shoot;
pub mod spawn;

use super::magic_registry::MagicRegistry;

/// Registers every ported magic.
pub fn register_all(registry: &mut MagicRegistry) {
    build::register(registry);
    drop::register(registry);
    explode::register(registry);
    shoot::register(registry);
    spawn::register(registry);
}
