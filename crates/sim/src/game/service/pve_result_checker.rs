//! Port of `J/game/service/PveResultChecker.java`.
//!
//! Java's `PveResultChecker extends ResultChecker`. The loop track ports `ResultChecker`; until
//! its shape is fixed this struct carries the two base fields it uses itself (`loser`, `is_end`)
//! with the same rules as `ResultChecker.setLoser`/`setEnd`, and the coordinator can swap them for
//! the real base when wiring `PveLoop`. `checkResult` reads the frame number and tick rate from
//! the context Java reaches through `getSessionObject().getGameContext()`, so it takes the
//! context as an argument.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use crate::game::domain::pve::pve_objective_target;
use crate::game::domain::pve::pve_scenario_rules::PveScenarioRules;
use crate::game::domain::pve::pve_win_condition::PveWinCondition;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;
use crate::game::service::pve::pve_scenario_installer::RuntimeState;

pub struct PveResultChecker {
    // ResultChecker base state.
    loser: Cell<Option<Master>>,
    is_end: Cell<bool>,

    cleared: Cell<bool>,
    failed: Cell<bool>,

    objective_installer_ids: RefCell<Vec<String>>,
    runtime: RefCell<Option<Rc<RuntimeState>>>,
    seen_objectives: RefCell<HashSet<i32>>,

    win_condition: Cell<PveWinCondition>,
    survive_seconds: Cell<i32>,
}

impl Default for PveResultChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl PveResultChecker {
    pub fn new() -> Self {
        Self {
            loser: Cell::new(None),
            is_end: Cell::new(false),
            cleared: Cell::new(false),
            failed: Cell::new(false),
            objective_installer_ids: RefCell::new(Vec::new()),
            runtime: RefCell::new(None),
            seen_objectives: RefCell::new(HashSet::new()),
            win_condition: Cell::new(PveWinCondition::DestroyObjectives),
            survive_seconds: Cell::new(0),
        }
    }

    // ResultChecker base.

    pub fn get_loser(&self) -> Option<Master> {
        self.loser.get()
    }

    pub fn set_end(&self) {
        self.is_end.set(true);
    }

    /// The first loser wins; later calls only keep the match ended.
    pub fn set_loser(&self, loser: Master) {
        self.is_end.set(true);
        if self.loser.get().is_some() {
            return;
        }
        self.loser.set(Some(loser));
    }

    pub fn is_end(&self) -> bool {
        self.is_end.get()
    }

    // Objectives are resolved by installer id on every check, so an objective installed later by
    // an InstallObject action is picked up as soon as it exists; one that is never installed
    // resolves to no object id and blocks the win forever.
    pub fn set_objective_installer_ids(&self, objective_installer_ids: &[String]) {
        *self.objective_installer_ids.borrow_mut() = objective_installer_ids.to_vec();
        self.seen_objectives.borrow_mut().clear();
    }

    pub fn set_runtime(&self, runtime: Option<Rc<RuntimeState>>) {
        *self.runtime.borrow_mut() = runtime;
    }

    pub fn configure_rules(&self, rules: Option<&PveScenarioRules>) {
        let default_rules = PveScenarioRules::default_rules();
        let effective = rules.unwrap_or(&default_rules);
        self.win_condition.set(effective.win_condition);
        if effective.win_condition == PveWinCondition::Survive {
            self.survive_seconds
                .set(effective.survive_seconds.unwrap_or(0));
        } else {
            self.survive_seconds.set(0);
        }
    }

    pub fn set_cleared(&self) {
        self.cleared.set(true);
        self.set_loser(Master::RightPlayer);
    }

    pub fn set_failed(&self) {
        self.failed.set(true);
        self.set_loser(Master::LeftPlayer);
    }

    pub fn check_result(&self, game_context: &GameContext) -> bool {
        if !self.cleared.get() && !self.failed.get() {
            // Lose condition: left character dies.
            if self.get_loser() == Some(Master::LeftPlayer) {
                self.set_failed();
            }
        }

        if !self.cleared.get() && !self.failed.get() {
            if self.win_condition.get() == PveWinCondition::Survive {
                self.check_survive(game_context);
            } else if self.are_all_objectives_terminal() {
                self.set_cleared();
            }
        }

        self.cleared.get() || self.failed.get()
    }

    fn check_survive(&self, game_context: &GameContext) {
        // The player only has to still be alive here, which the lose check above already
        // guarantees for this branch to be reached. Destroying every objective ends the match
        // early; a scenario with no objectives is cleared by the timer alone.
        if game_context.get_frame_num()
            >= self.get_survive_frame_threshold(game_context.get_tick_rate())
            || self.are_all_objectives_terminal()
        {
            self.set_cleared();
        }
    }

    pub fn get_win_condition(&self) -> PveWinCondition {
        self.win_condition.get()
    }

    pub fn get_survive_seconds(&self) -> i32 {
        self.survive_seconds.get()
    }

    // The frame the survive timer runs out on at this tick rate; never for any other win condition.
    pub fn get_survive_frame_threshold(&self, tick_rate: i32) -> i32 {
        if self.win_condition.get() == PveWinCondition::Survive {
            self.survive_seconds.get().wrapping_mul(tick_rate)
        } else {
            i32::MAX
        }
    }

    pub fn get_objectives_total(&self) -> i32 {
        self.objective_installer_ids.borrow().len() as i32
    }

    // Objectives that are not terminal yet, counting one that is not installed yet.
    pub fn count_objectives_remaining(&self) -> i32 {
        let installer_ids = self.objective_installer_ids.borrow().clone();
        let runtime = self.runtime.borrow().clone();
        let mut remaining = 0;

        for installer_id in &installer_ids {
            let objective = runtime
                .as_ref()
                .and_then(|runtime| runtime.get_installed_game_object(Some(installer_id)));
            let Some(objective) = objective else {
                // Not installed yet: this objective blocks the win.
                remaining += 1;
                continue;
            };
            if self.seen_objectives.borrow().contains(&objective.get_id()) {
                continue;
            }
            if pve_objective_target::is_terminal(Some(&objective)) {
                self.seen_objectives.borrow_mut().insert(objective.get_id());
                continue;
            }

            remaining += 1;
        }

        remaining
    }

    fn are_all_objectives_terminal(&self) -> bool {
        if self.objective_installer_ids.borrow().is_empty() || self.runtime.borrow().is_none() {
            return false;
        }

        self.count_objectives_remaining() == 0
    }
}
