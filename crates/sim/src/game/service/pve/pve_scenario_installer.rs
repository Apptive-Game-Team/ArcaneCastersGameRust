//! Port of `J/game/service/pve/PveScenarioInstaller.java`.
//!
//! Java's installer is a prototype bean shared by the loop, the script system and the result
//! checker. Here it is an `Rc<PveScenarioInstaller>` with interior mutability, and
//! [`RuntimeState`] is an `Rc` handed to the result checker.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::domain::pve::pve_install_object::PveInstallObject;
use crate::game::service::game_context::GameContext;

use super::pve_scenario_components::PveScenarioComponents;

/// Java's `PveScenarioInstaller.RuntimeState`.
#[derive(Default)]
pub struct RuntimeState {
    installed_object_ids: RefCell<HashMap<String, i32>>,
    // The installed objects themselves. A new GameObject joins the context's object list only on
    // the next frame, so looking it up there by id finds nothing right after install; holding the
    // reference keeps "not in the world yet" apart from "destroyed".
    installed_objects: RefCell<HashMap<String, GameObjectRef>>,
}

impl RuntimeState {
    pub fn new() -> Self {
        Self::default()
    }

    /// -1 when `installer_id` was never installed (Java's `getOrDefault(installerId, -1)`).
    pub fn get_installed_object_id(&self, installer_id: Option<&str>) -> i32 {
        installer_id
            .and_then(|id| self.installed_object_ids.borrow().get(id).copied())
            .unwrap_or(-1)
    }

    pub fn get_installed_game_object(&self, installer_id: Option<&str>) -> Option<GameObjectRef> {
        installer_id.and_then(|id| self.installed_objects.borrow().get(id).cloned())
    }

    pub fn register(&self, installer_id: &str, game_object: &GameObjectRef) {
        self.installed_object_ids
            .borrow_mut()
            .insert(installer_id.to_owned(), game_object.get_id());
        self.installed_objects
            .borrow_mut()
            .insert(installer_id.to_owned(), game_object.clone());
    }
}

#[derive(Default)]
pub struct PveScenarioInstaller {
    runtime: RefCell<Option<Rc<RuntimeState>>>,
    components: RefCell<Option<Rc<dyn PveScenarioComponents>>>,
    // A new GameObject gets its components from its prefab initializer only when it starts, a
    // frame after it is created, so nothing can be adjusted at install time. Every installed
    // object waits here, with its max_hp override (or None), until finish_pending_setup finds it
    // started; PveScriptSystem calls that every frame.
    pending_setup: RefCell<Vec<(GameObjectRef, Option<i32>)>>,
}

impl PveScenarioInstaller {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets how scenario structures lose their lifetime component. Without it, installed objects
    /// keep their lifetimes.
    pub fn set_components(&self, components: Rc<dyn PveScenarioComponents>) {
        *self.components.borrow_mut() = Some(components);
    }

    pub fn get_runtime(&self) -> Option<Rc<RuntimeState>> {
        self.runtime.borrow().clone()
    }

    pub fn install(&self, installers: &[PveInstallObject], game_context: &GameContext) {
        *self.runtime.borrow_mut() = Some(Rc::new(RuntimeState::new()));

        for install_object in installers {
            self.install_one(install_object, game_context);
        }
    }

    /// Installs one object outside the initial batch, for the InstallObject action: registers it
    /// under `installer_id` so later events, speakers and objectives can reference it, same as
    /// the scenario's own installer rows.
    pub fn install_one(
        &self,
        install_object: &PveInstallObject,
        game_context: &GameContext,
    ) -> GameObjectRef {
        let runtime = self
            .runtime
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(RuntimeState::new()))
            .clone();

        let game_object = GameObject::new(
            install_object.master,
            install_object.prefab_type,
            install_object.position,
            game_context,
        );

        self.apply_max_hp_override(&game_object, install_object.max_hp);
        runtime.register(&install_object.installer_id, &game_object);
        game_object
    }

    pub fn get_installed_object(
        &self,
        _game_context: &GameContext,
        installer_id: Option<&str>,
    ) -> Option<GameObjectRef> {
        let runtime = self.runtime.borrow().clone()?;
        match installer_id {
            Some(id) if !id.trim().is_empty() => runtime.get_installed_game_object(Some(id)),
            _ => None,
        }
    }

    fn apply_max_hp_override(&self, game_object: &GameObjectRef, max_hp: Option<i32>) {
        self.pending_setup
            .borrow_mut()
            .push((game_object.clone(), max_hp));
        self.finish_pending_setup();
    }

    pub fn finish_pending_setup(&self) {
        // Work on a taken list: setup calls into the object, which must not meet a held borrow.
        let pending = std::mem::take(&mut *self.pending_setup.borrow_mut());
        let mut still_waiting = Vec::new();
        for (game_object, max_hp) in pending {
            if game_object.is_destroyed() {
                continue;
            }
            if !game_object.is_initialized() {
                still_waiting.push((game_object, max_hp));
                continue;
            }
            // Scenario structures stay until the player breaks them. Buildings borrowed from
            // player magics (GroundCannon, RockTurret, ...) carry a lifetime; an objective that
            // expires on its own hands the player a free win.
            let components = self.components.borrow().clone();
            if let Some(components) = components {
                components.remove_lifetime_components(&game_object);
            }
            if let (Some(max_hp), Some(mob)) = (max_hp, Self::find_health_mob(&game_object)) {
                mob.override_max_hp(max_hp);
            }
        }
        if !still_waiting.is_empty() {
            let mut pending = self.pending_setup.borrow_mut();
            still_waiting.append(&mut pending);
            *pending = still_waiting;
        }
    }

    /// The mob whose hp is the structure's hp. A PVE boss also carries a Spawner, which is a Mob
    /// with hp 0, so prefer the PveObjectiveTarget and never pick the Spawner.
    pub fn find_health_mob(game_object: &GameObject) -> Option<Rc<dyn PveHealthMob>> {
        let mut fallback: Option<Rc<dyn PveHealthMob>> = None;
        for mob in game_object.get_components::<dyn PveHealthMob>() {
            if mob.is_objective_target() {
                return Some(mob);
            }
            if fallback.is_none() && !mob.is_spawner() {
                fallback = Some(mob);
            }
        }
        fallback
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::component_interfaces;
    use crate::game::domain::object::component::component::{Component, ComponentBase};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::{Master, Status};

    struct BossMob {
        base: ComponentBase,
        max_hp: Cell<i32>,
        hp: Cell<i32>,
    }

    impl Component for BossMob {
        fn base(&self) -> &ComponentBase {
            &self.base
        }
        component_interfaces!(PveHealthMob);
    }

    impl PveHealthMob for BossMob {
        fn get_hp(&self) -> i32 {
            self.hp.get()
        }
        fn get_max_hp(&self) -> i32 {
            self.max_hp.get()
        }
        fn override_max_hp(&self, new_max_hp: i32) {
            self.max_hp.set(new_max_hp);
            self.hp.set(new_max_hp);
        }
    }

    // The prefab initializer adds the boss mob only when the object starts, a frame after
    // install, so max_hp has to wait for it instead of being dropped.
    #[test]
    fn max_hp_override_waits_for_the_boss_mob_to_appear() {
        let context = GameContext::for_test();
        let installer = PveScenarioInstaller::new();
        let boss = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::PveNatureSlimeNest,
            Vector3::ZERO,
            &context,
        );
        installer.apply_max_hp_override(&boss, Some(600));

        let boss_mob = Rc::new(BossMob {
            base: ComponentBase::new(&boss),
            max_hp: Cell::new(1000),
            hp: Cell::new(1000),
        });
        boss.add_component(boss_mob.clone());
        boss.flush_components();
        installer.finish_pending_setup();
        // Still initializing: nothing is applied yet.
        assert_eq!(boss_mob.get_max_hp(), 1000);

        boss.set_status(Status::Idle);

        installer.finish_pending_setup();
        assert_eq!(boss_mob.get_max_hp(), 600);
        assert_eq!(boss_mob.get_hp(), 600);

        // Applied once: a later call leaves a changed value alone.
        boss_mob.hp.set(10);
        installer.finish_pending_setup();
        assert_eq!(boss_mob.get_hp(), 10);
    }
}
