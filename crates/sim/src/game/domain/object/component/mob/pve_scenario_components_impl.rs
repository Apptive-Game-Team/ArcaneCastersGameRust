//! The real `PveScenarioComponents` (`crate::game::service::pve::pve_scenario_components`). No
//! Java file maps here: Java's PVE engine calls `TimedSelfDestroyer`, `PveShieldComponent` and
//! `Spawner` directly.
//!
//! `remove_lifetime_components` and `add_shield` use the real [`TimedSelfDestroyer`] and
//! [`PveShieldComponent`]. `Spawner` is a magic-track class that is not part of this module, so
//! the spawner half goes through [`SpawnerFactory`], which the magic track implements and the
//! session setup injects:
//!
//! ```ignore
//! let components = PveScenarioComponentsImpl::new(Rc::new(spawner_factory));
//! installer.set_components(Rc::new(components));
//! ```

use std::rc::Rc;

use super::pve_shield_component::PveShieldComponent;
use crate::game::domain::object::component::component::is_instance;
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
