//! Everything `J/game/service/PveLoop.java` does that is not the shared loop. No Java file maps
//! one to one; see the doc comment of `crate::game::domain::pve` for how `PveLoop` calls it.

use std::rc::Rc;

use super::pve_scenario_components::PveScenarioComponents;
use super::pve_scenario_installer::PveScenarioInstaller;
use super::pve_scenario_registry::{PveScenarioRegistry, PveScenarioRegistryError};
use super::pve_session_sink::PveSessionSink;
use crate::game::domain::session_type::SessionType;
use crate::game::dto::result::result_mmr_dto::ResultMmrDto;
use crate::game::service::game_context::GameContext;
use crate::game::service::pve_result_checker::PveResultChecker;
use crate::game::service::system::game_system::GameSystem;
use crate::game::service::system::pve_objective_system::PveObjectiveSystem;
use crate::game::service::system::pve_script_system::PveScriptSystem;

/// `PveLoop.DEFAULT_SCENARIO_ID`: used when the session carries no scenario id.
pub const DEFAULT_SCENARIO_ID: i64 = 1;

/// The PVE half of a session: the installed scenario, its script and objective systems and the
/// result checker. Built once in `PveLoop.init`, called every frame from `beforeResultCheck`.
pub struct PveMatch {
    installer: Rc<PveScenarioInstaller>,
    result_checker: Rc<PveResultChecker>,
    script_system: PveScriptSystem,
    objective_system: PveObjectiveSystem,
}

impl PveMatch {
    /// `PveLoop.init` after `initializeLoop`: creates the result checker and the systems, loads
    /// the scenario (`scenario_id` of the session, or [`DEFAULT_SCENARIO_ID`]), installs its
    /// objects and points the script system and the result checker at the installed runtime.
    ///
    /// A PVE loop always sets up a scenario regardless of the session type. An unknown scenario id
    /// is an error here where Java throws `IllegalArgumentException`.
    pub fn setup(
        registry: &PveScenarioRegistry,
        scenario_id: Option<i64>,
        game_context: &GameContext,
        sink: Rc<dyn PveSessionSink>,
        components: Rc<dyn PveScenarioComponents>,
    ) -> Result<Self, PveScenarioRegistryError> {
        let result_checker = Rc::new(PveResultChecker::new());
        let objective_system = PveObjectiveSystem::new(result_checker.clone(), sink.clone());

        let scenario = registry.get_scenario(scenario_id.unwrap_or(DEFAULT_SCENARIO_ID))?;

        let installer = Rc::new(PveScenarioInstaller::new());
        installer.set_components(components.clone());
        installer.install(&scenario.installers, game_context);

        // Objectives are resolved by installer id on every check (see PveResultChecker), so an
        // objective installed later by an InstallObject action is picked up once it exists.
        result_checker.set_objective_installer_ids(&scenario.objective_installer_ids);
        result_checker.set_runtime(installer.get_runtime());
        result_checker.configure_rules(Some(&scenario.rules));

        let mut script_system = PveScriptSystem::new();
        script_system.set_runtime(installer.get_runtime());
        script_system.set_installer(installer.clone());
        script_system.set_sink(sink);
        script_system.set_components(components);
        script_system.set_scenario(scenario);

        Ok(Self {
            installer,
            result_checker,
            script_system,
            objective_system,
        })
    }

    /// `PveLoop.hasTimeLimit`. A boss fight is not a race against the PVP clock: at the time limit
    /// the loop compared hp with the untouched right side and scored a loss, which cut long
    /// scenarios off mid-fight. A scenario ends on its own objectives or Survive timer, or when
    /// the player dies.
    pub fn has_time_limit() -> bool {
        false
    }

    /// `PveLoop.beforeResultCheck`: runs the script, then sends the objective when it changed.
    pub fn before_result_check(&mut self, game_context: &GameContext, session_type: SessionType) {
        if session_type != SessionType::PVE {
            return;
        }

        self.script_system.update(game_context);
        self.objective_system.update(game_context);
    }

    /// `PveLoop.sendPveStateTo`: answers a client's `pveSync` request on the loop thread, with the
    /// current objective, the recent script events newer than `last_event_seq`, then every state
    /// channel set so far, to that user only.
    pub fn send_pve_state_to(
        &mut self,
        game_context: &GameContext,
        user_id: i64,
        last_event_seq: i32,
    ) {
        self.objective_system.send_current_to(game_context, user_id);
        self.script_system
            .send_recent_events_to(game_context, user_id, last_event_seq);
        self.script_system.send_states_to(game_context, user_id);
    }

    /// The loop's `ResultChecker`: `ctx.setResultChecker(resultChecker)` takes this.
    pub fn result_checker(&self) -> &Rc<PveResultChecker> {
        &self.result_checker
    }

    pub fn installer(&self) -> &Rc<PveScenarioInstaller> {
        &self.installer
    }

    /// `PveLoop.handleGameEnd`, the broadcast: PVE has no rating, so the result carries zeros.
    pub fn game_end_mmr() -> ResultMmrDto {
        ResultMmrDto {
            last_left_mmr: 0,
            last_right_mmr: 0,
            new_left_mmr: 0,
            new_right_mmr: 0,
        }
    }

    /// `PveLoop.handleGameEnd`, the users to `markOnline` after the broadcast: each side with a
    /// non-negative user id (the bot or empty side is -1).
    pub fn users_to_mark_online(left_user_id: i64, right_user_id: i64) -> Vec<i64> {
        [left_user_id, right_user_id]
            .into_iter()
            .filter(|user_id| *user_id >= 0)
            .collect()
    }
}
