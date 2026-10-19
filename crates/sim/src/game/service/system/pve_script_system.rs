//! Port of `J/game/service/system/PveScriptSystem.java`.
//!
//! Java wires the scenario, the runtime state and the installer with `@Setter`s on a prototype
//! bean; the setters keep their names. The session object and the components the script creates
//! are reached through [`PveSessionSink`] and [`PveScenarioComponents`] (see those modules).

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::{Rc, Weak};

use tracing::error;

use super::game_system::GameSystem;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_install_object::PveInstallObject;
use crate::game::domain::pve::pve_install_object_action::PveInstallObjectAction;
use crate::game::domain::pve::pve_objective_target;
use crate::game::domain::pve::pve_scenario::PveScenario;
use crate::game::domain::pve::pve_scenario_action::PveScenarioAction;
use crate::game::domain::pve::pve_scenario_event::PveScenarioEvent;
use crate::game::domain::pve::pve_set_spawner_action::PveSetSpawnerAction;
use crate::game::domain::pve::pve_spawn_wave_action::PveSpawnWaveAction;
use crate::game::domain::pve::pve_trigger_type::PveTriggerType;
use crate::game::dto::Master;
use crate::game::dto::pve::pve_script_event_dto::PveScriptEventDto;
use crate::game::service::game_context::GameContext;
use crate::game::service::pve::pve_scenario_components::{
    PveScenarioComponents, SPAWNER_DEFAULT_BURST_SPACING, SPAWNER_DEFAULT_SPAWN_INTERVAL_SEC,
};
use crate::game::service::pve::pve_scenario_installer::{PveScenarioInstaller, RuntimeState};
use crate::game::service::pve::pve_session_sink::PveSessionSink;
use crate::game::util::panics::panic_message;

/// `GameLoop.LEGACY_TICK_RATE`: the tick rate `FrameNumGte` values are written in.
pub const LEGACY_TICK_RATE: i32 = 20;

/// How many seconds back a `pveSync` request replays script events.
pub const REPLAY_SECONDS: i32 = 10;

struct SentEvent {
    dto: PveScriptEventDto,
    frame_num: i32,
}

#[derive(Default)]
pub struct PveScriptSystem {
    scenario: Option<Rc<PveScenario>>,
    runtime: Option<Rc<RuntimeState>>,
    installer: Option<Rc<PveScenarioInstaller>>,
    sink: Option<Rc<dyn PveSessionSink>>,
    components: Option<Rc<dyn PveScenarioComponents>>,

    sent_events: Vec<SentEvent>,
    last_seq: i32,

    fired: HashSet<String>,
    shield_attached: Vec<GameObjectRef>,
}

impl PveScriptSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_scenario(&mut self, scenario: PveScenario) {
        self.scenario = Some(Rc::new(scenario));
    }

    pub fn set_runtime(&mut self, runtime: Option<Rc<RuntimeState>>) {
        self.runtime = runtime;
    }

    pub fn set_installer(&mut self, installer: Rc<PveScenarioInstaller>) {
        self.installer = Some(installer);
    }

    pub fn set_sink(&mut self, sink: Rc<dyn PveSessionSink>) {
        self.sink = Some(sink);
    }

    pub fn set_components(&mut self, components: Rc<dyn PveScenarioComponents>) {
        self.components = Some(components);
    }

    // A shielded installer gets its PveShieldComponent the first frame it is installed (it may be
    // installed late by an InstallObject action). Whether the shield is up is not decided here:
    // the component asks again on every damage attempt.
    fn attach_shields(&mut self, game_context: &GameContext, scenario: &PveScenario) {
        let shields = &scenario.shields;
        if shields.is_empty() {
            return;
        }
        let Some(components) = self.components.clone() else {
            return;
        };
        for shield in shields {
            let Some(target) = self.resolve_target(Some(&shield.installer_id), game_context) else {
                continue;
            };
            if target.is_destroyed() {
                continue;
            }
            if self
                .shield_attached
                .iter()
                .any(|attached| Rc::ptr_eq(attached, &target))
            {
                continue;
            }
            self.shield_attached.push(target.clone());
            let source_ids: Vec<String> = shields
                .iter()
                .filter(|row| row.installer_id == shield.installer_id)
                .map(|row| row.source_installer_id.clone())
                .collect();
            // The component lives on an object the runtime holds, so it must not hold the
            // runtime strongly.
            let runtime: Weak<RuntimeState> = self
                .installer
                .as_ref()
                .and_then(|installer| installer.get_runtime())
                .map(|runtime| Rc::downgrade(&runtime))
                .unwrap_or_default();
            components.add_shield(
                &target,
                Rc::new(move || Self::is_any_source_alive(&source_ids, &runtime)),
            );
        }
    }

    // A source that was never installed does not count.
    fn is_any_source_alive(source_ids: &[String], runtime: &Weak<RuntimeState>) -> bool {
        let Some(runtime) = runtime.upgrade() else {
            return false;
        };
        source_ids.iter().any(|source_id| {
            runtime
                .get_installed_game_object(Some(source_id))
                .is_some_and(|source| !pve_objective_target::is_terminal(Some(&source)))
        })
    }

    fn is_satisfied(&self, event_spec: &PveScenarioEvent, game_context: &GameContext) -> bool {
        match event_spec.trigger_type {
            PveTriggerType::FrameNumGte => {
                game_context.get_frame_num().wrapping_mul(LEGACY_TICK_RATE)
                    >= event_spec.value.wrapping_mul(game_context.get_tick_rate())
            }
            PveTriggerType::SecondsGte => {
                game_context.get_frame_num()
                    >= event_spec.value.wrapping_mul(game_context.get_tick_rate())
            }
            PveTriggerType::InstallerHpPercentLte => {
                self.is_hp_percent_lte(event_spec, game_context)
            }
            PveTriggerType::InstallerDestroyed => {
                self.is_installer_destroyed(event_spec, game_context)
            }
        }
    }

    fn is_hp_percent_lte(&self, event_spec: &PveScenarioEvent, game_context: &GameContext) -> bool {
        let Some(target) =
            self.resolve_target(event_spec.target_installer_id.as_deref(), game_context)
        else {
            return false;
        };
        let Some(mob) = PveScenarioInstaller::find_health_mob(&target) else {
            return false;
        };
        if mob.get_max_hp() <= 0 || mob.get_hp() <= 0 {
            return false;
        }
        // Math.round(double): floor(x + 0.5).
        let percent =
            (f64::from(mob.get_hp()) * 100.0 / f64::from(mob.get_max_hp()) + 0.5).floor() as i64;
        percent <= i64::from(event_spec.value)
    }

    fn is_installer_destroyed(
        &self,
        event_spec: &PveScenarioEvent,
        game_context: &GameContext,
    ) -> bool {
        let target = self.resolve_target(event_spec.target_installer_id.as_deref(), game_context);
        // Not installed yet: the event does not fire.
        target.is_some_and(|target| pve_objective_target::is_terminal(Some(&target)))
    }

    fn resolve_target(
        &self,
        installer_id: Option<&str>,
        game_context: &GameContext,
    ) -> Option<GameObjectRef> {
        self.installer
            .as_ref()
            .and_then(|installer| installer.get_installed_object(game_context, installer_id))
    }

    fn send_dialogue_if_any(&mut self, event_spec: &PveScenarioEvent, game_context: &GameContext) {
        if event_spec.lines.is_empty() {
            return;
        }
        let speaker_object_id = self.runtime.as_ref().map_or(-1, |runtime| {
            runtime.get_installed_object_id(event_spec.speaker_installer_id.as_deref())
        });
        let frame_num = game_context.get_frame_num();
        self.last_seq += 1;
        let event = PveScriptEventDto {
            key: event_spec.key.clone().unwrap_or_default(),
            speaker_object_id,
            lines: event_spec.lines.clone(),
            seq: self.last_seq,
        };
        self.prune_sent_events(frame_num, game_context.get_tick_rate());
        self.sent_events.push(SentEvent {
            dto: event.clone(),
            frame_num,
        });
        if let Some(sink) = &self.sink {
            sink.send_script_event(sink.get_left_user_id(), &event);
            sink.send_script_event(sink.get_right_user_id(), &event);
        }
    }

    fn prune_sent_events(&mut self, frame_num: i32, tick_rate: i32) {
        self.sent_events
            .retain(|sent| frame_num - sent.frame_num <= REPLAY_SECONDS * tick_rate);
    }

    /// Sends one user the events sent live within the last [`REPLAY_SECONDS`] seconds whose seq is
    /// greater than `last_event_seq`, oldest first.
    pub fn send_recent_events_to(
        &mut self,
        game_context: &GameContext,
        user_id: i64,
        last_event_seq: i32,
    ) {
        let frame_num = game_context.get_frame_num();
        self.prune_sent_events(frame_num, game_context.get_tick_rate());
        let Some(sink) = &self.sink else {
            return;
        };
        for sent in &self.sent_events {
            if sent.dto.seq > last_event_seq {
                sink.send_script_event(user_id, &sent.dto);
            }
        }
    }

    fn run_actions(&self, event_spec: &PveScenarioEvent, game_context: &GameContext) {
        for action in &event_spec.actions {
            // One broken action (a bad prefab, a missing installer) is logged and skipped; the
            // event's other actions and the match go on.
            let result = catch_unwind(AssertUnwindSafe(|| match action {
                PveScenarioAction::SpawnWave(spawn_wave) => {
                    self.run_spawn_wave(spawn_wave, game_context)
                }
                PveScenarioAction::InstallObject(install_object) => {
                    self.run_install_object(install_object, game_context)
                }
                PveScenarioAction::SetSpawner(set_spawner) => {
                    self.run_set_spawner(set_spawner, game_context)
                }
            }));
            if let Err(payload) = result {
                error!(
                    "[PVE] action failed, skipped; event: {}, action: {:?}: {}",
                    event_spec.id,
                    action,
                    panic_message(payload.as_ref())
                );
            }
        }
    }

    fn is_satisfied_safely(
        &mut self,
        event_spec: &PveScenarioEvent,
        game_context: &GameContext,
    ) -> bool {
        match catch_unwind(AssertUnwindSafe(|| {
            self.is_satisfied(event_spec, game_context)
        })) {
            Ok(satisfied) => satisfied,
            Err(payload) => {
                // A trigger that cannot be evaluated never fires, rather than ending the match.
                self.fired.insert(event_spec.id.clone());
                error!(
                    "[PVE] trigger failed, event disabled; event: {}: {}",
                    event_spec.id,
                    panic_message(payload.as_ref())
                );
                false
            }
        }
    }

    fn run_spawn_wave(&self, action: &PveSpawnWaveAction, game_context: &GameContext) {
        let count = action.count.max(1);
        let center_offset = (count - 1) as f32 / 2.0;
        for i in 0..count {
            let offset_x = (i as f32 - center_offset) * SPAWNER_DEFAULT_BURST_SPACING;
            let position = Vector3::new(
                action.position_x as f32 + offset_x,
                0.0,
                action.position_z as f32,
            );
            GameObject::new(
                Master::RightPlayer,
                action.prefab_type,
                position,
                game_context,
            );
        }
    }

    fn run_install_object(&self, action: &PveInstallObjectAction, game_context: &GameContext) {
        let Some(installer) = &self.installer else {
            return;
        };
        let spec = PveInstallObject {
            installer_id: action.installer_id.clone(),
            prefab_type: action.prefab_type,
            master: Master::RightPlayer,
            position: Vector3::new(action.position_x as f32, 0.0, action.position_z as f32),
            max_hp: action.max_hp,
        };
        installer.install_one(&spec, game_context);
    }

    fn run_set_spawner(&self, action: &PveSetSpawnerAction, game_context: &GameContext) {
        let Some(installer) = &self.installer else {
            return;
        };
        let Some(target) = installer.get_installed_object(game_context, Some(&action.installer_id))
        else {
            return;
        };
        let Some(components) = &self.components else {
            return;
        };

        components.remove_spawner(&target);

        if action.count > 0 {
            let interval = action
                .interval_seconds
                .unwrap_or(SPAWNER_DEFAULT_SPAWN_INTERVAL_SEC);
            components.add_spawner(&target, action.prefab_type, interval, action.count);
        }
    }
}

impl GameSystem for PveScriptSystem {
    fn update(&mut self, game_context: &GameContext) {
        let Some(scenario) = self.scenario.clone() else {
            return;
        };
        if let Some(installer) = self.installer.clone() {
            installer.finish_pending_setup();
            self.attach_shields(game_context, &scenario);
        }

        for event_spec in &scenario.events {
            if self.fired.contains(&event_spec.id) {
                continue;
            }
            if !self.is_satisfied_safely(event_spec, game_context) {
                continue;
            }
            // Marked fired first, so an event whose trigger or action throws is not retried
            // every frame.
            self.fired.insert(event_spec.id.clone());
            let dialogue = catch_unwind(AssertUnwindSafe(|| {
                self.send_dialogue_if_any(event_spec, game_context)
            }));
            if let Err(payload) = dialogue {
                error!(
                    "[PVE] dialogue failed; event: {}: {}",
                    event_spec.id,
                    panic_message(payload.as_ref())
                );
            }
            self.run_actions(event_spec, game_context);
        }
    }
}
