//! Bridge for the components the PVE engine creates or removes. No Java file maps here.
//!
//! The Java engine news up `Spawner` and `PveShieldComponent` and removes `Spawner` and
//! `TimedSelfDestroyer` components by class. Those components belong to the components track and
//! may not exist yet when this module compiles, so the engine reaches them through this trait.
//! The session setup implements it once against the real components (see the doc comment of
//! `crate::game::domain::pve` for the exact calls); tests implement it with local components.

use std::rc::Rc;

use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// `Spawner.DEFAULT_SPAWN_INTERVAL_SEC`.
pub const SPAWNER_DEFAULT_SPAWN_INTERVAL_SEC: f32 = 2.0;
/// `Spawner.DEFAULT_BURST_SPACING`, the x distance between objects of one wave.
pub const SPAWNER_DEFAULT_BURST_SPACING: f32 = 0.5;

pub trait PveScenarioComponents {
    /// `for (TimedSelfDestroyer l : go.getComponents(TimedSelfDestroyer.class)) go.removeComponent(l)`.
    fn remove_lifetime_components(&self, game_object: &GameObjectRef);

    /// `Spawner existing = go.getComponent(Spawner.class); if (existing != null) go.removeComponent(existing)`.
    fn remove_spawner(&self, game_object: &GameObjectRef);

    /// `go.addComponent(new Spawner(go, 0, prefabType, interval, false, count))`, where `interval`
    /// is `interval_seconds` or [`SPAWNER_DEFAULT_SPAWN_INTERVAL_SEC`] when it is `None`. Only
    /// called with `count > 0`.
    fn add_spawner(
        &self,
        game_object: &GameObjectRef,
        prefab_type: Option<PrefabType>,
        interval_seconds: f32,
        count: i32,
    );

    /// `go.addComponent(new PveShieldComponent(go, shieldUp))`.
    fn add_shield(&self, game_object: &GameObjectRef, shield_up: Rc<dyn Fn() -> bool>);
}
