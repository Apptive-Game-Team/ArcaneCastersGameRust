//! The real `PveScenarioComponents` (`crate::game::service::pve::pve_scenario_components`). No
//! Java file maps here: Java's PVE engine calls `TimedSelfDestroyer`, `PveShieldComponent` and
//! `Spawner` directly.
//!
//! `remove_lifetime_components` and `add_shield` use the real [`TimedSelfDestroyer`] and
//! [`PveShieldComponent`]. The spawner half goes through [`SpawnerFactory`], so tests can swap
//! it; [`MagicSpawnerFactory`] is the real one over the magic track's `Spawner`:
//!
//! ```ignore
//! installer.set_components(Rc::new(PveScenarioComponentsImpl::standard()));
//! ```

use std::rc::Rc;

use tracing::warn;

use super::pve_shield_component::PveShieldComponent;
use crate::game::domain::object::component::component::is_instance;
use crate::game::domain::object::component::magic::spawner::Spawner;
use crate::game::domain::object::component::timed_self_destroyer::TimedLifetime;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::service::pve::pve_scenario_components::PveScenarioComponents;

/// The `Spawner` half of [`PveScenarioComponents`]
/// (`J/game/domain/object/component/magic/Spawner.java`, ported by the magic track). The magic
/// track's `Spawner` module implements it:
///
/// - `remove_spawner` is `Spawner existing = go.getComponent(Spawner.class); if (existing != null)
///   go.removeComponent(existing)`;
/// - `add_spawner` is `go.addComponent(new Spawner(go, 0, prefabType, interval, false, count))`.
pub trait SpawnerFactory {
    fn remove_spawner(&self, game_object: &GameObjectRef);

    fn add_spawner(
        &self,
        game_object: &GameObjectRef,
        prefab_type: Option<PrefabType>,
        interval_seconds: f32,
        count: i32,
    );
}

pub struct PveScenarioComponentsImpl {
    spawners: Rc<dyn SpawnerFactory>,
}

impl PveScenarioComponentsImpl {
    pub fn new(spawners: Rc<dyn SpawnerFactory>) -> Self {
        Self { spawners }
    }

    /// With the real [`MagicSpawnerFactory`].
    pub fn standard() -> Self {
        Self::new(Rc::new(MagicSpawnerFactory))
    }
}

/// [`SpawnerFactory`] over the real `Spawner`.
pub struct MagicSpawnerFactory;

impl SpawnerFactory for MagicSpawnerFactory {
    fn remove_spawner(&self, game_object: &GameObjectRef) {
        if let Some(existing) = game_object.get_component::<Spawner>() {
            game_object.remove_component(existing.as_ref());
        }
    }

    fn add_spawner(
        &self,
        game_object: &GameObjectRef,
        prefab_type: Option<PrefabType>,
        interval_seconds: f32,
        count: i32,
    ) {
        // Java passes a null prefab type through and the spawner fails on its first spawn; the
        // Rust Spawner needs a type, so a spawner without one is not added at all.
        let Some(prefab_type) = prefab_type else {
            warn!("[PveScenario] spawner without a prefab type skipped");
            return;
        };
        game_object.add_component(Spawner::with_options(
            game_object,
            0,
            prefab_type,
            interval_seconds,
            false,
            count,
        ));
    }
}

impl PveScenarioComponents for PveScenarioComponentsImpl {
    fn remove_lifetime_components(&self, game_object: &GameObjectRef) {
        // getComponents(TimedSelfDestroyer.class) also matches RandomAreaSpawner, which embeds the
        // lifetime and is found as a `TimedLifetime`.
        for component in game_object.get_all_components() {
            if is_instance::<dyn TimedLifetime>(component.as_ref()) {
                game_object.remove_component(component.as_ref());
            }
        }
    }

    fn remove_spawner(&self, game_object: &GameObjectRef) {
        self.spawners.remove_spawner(game_object);
    }

    fn add_spawner(
        &self,
        game_object: &GameObjectRef,
        prefab_type: Option<PrefabType>,
        interval_seconds: f32,
        count: i32,
    ) {
        self.spawners
            .add_spawner(game_object, prefab_type, interval_seconds, count);
    }

    fn add_shield(&self, game_object: &GameObjectRef, shield_up: Rc<dyn Fn() -> bool>) {
        game_object.add_component(PveShieldComponent::new(game_object, shield_up));
    }
}
