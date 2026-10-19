// Ported from J/game/domain/pve.
//
// The PVE engine is data and plain functions; `PveLoop` (owned by the loop track) is the glue.
// `PveLoop.java` extends `WordOnlineLoop`, so it is not ported here. This is the shape it takes
// on top of the shared loop, with everything it needs in `service::pve::pve_match::PveMatch`:
//
// ```text
// struct PveLoop { base: WordOnlineLoop, registry: PveScenarioRegistry, pve: Option<PveMatch> }
//
// init(session_object, on_terminated):
//     game_context.init(session_object, self); initialize_loop(.., false);
//     pve = PveMatch::setup(&registry, session_object.scenario_id, &ctx,
//                           sink,        // Rc<dyn PveSessionSink> over the SessionObject
//                           components)  // Rc<dyn PveScenarioComponents> over Spawner et al.
//                ?;                      // unknown scenario id fails the session like Java
//     ctx.set_result_checker(pve.result_checker());   // ResultChecker for check_result(&ctx)
//
// has_time_limit()            -> PveMatch::has_time_limit()   // false
// before_result_check()       -> pve.before_result_check(&ctx, session_type)
// send_pve_state_to(u, seq)   -> pve.send_pve_state_to(&ctx, u, seq)   // the `pveSync` input
// handle_game_end():
//     broadcast_result(PveMatch::game_end_mmr());          // zero mmr
//     for user in PveMatch::users_to_mark_online(left, right) { user_service.mark_online(user) }
//     close();
// ```
//
// `PveResultChecker::check_result` takes the `GameContext` because Java reaches it through the
// session object. The base `ResultChecker` (`broadcastResult`, `getWinnerId`) is the loop track's:
// `PveResultChecker` keeps `loser` and `is_end` with the same rules so the two can be joined.
//
// Intended behavior difference (AGENTS.md section 6): on a PVE win the server writes
// `user_scenarios` FINISHED as soon as the result is decided, before statistics and the lobby
// notification. That write lives in the server crate, not here.
//
// Bridges to other tracks, to be replaced or implemented at wiring time:
// - `PveSessionSink` for `SessionObject.sendFrameInfo` and the user ids.
// - `PveScenarioComponents` for `Spawner`, `PveShieldComponent` and `TimedSelfDestroyer`.
//   `PveShieldComponent` and `PVEBossMob` themselves belong to the components track.
// - `PveHealthMob` for `Mob.getHp/getMaxHp/overrideMaxHp`; every concrete mob lists it in
//   `component_interfaces!`, and `PVEBossMob` also implements `PveObjectiveTarget`.
// - `PveWinCondition` here is the real one; `dto::pve::pve_objective_dto` keeps a placeholder
//   with the same variants and `From` converts.
pub mod pve_dialogue;
pub mod pve_health_mob;
pub mod pve_install_object;
pub mod pve_install_object_action;
pub mod pve_objective_target;
pub mod pve_pull_player_units_action;
pub mod pve_scenario;
pub mod pve_scenario_action;
pub mod pve_scenario_event;
pub mod pve_scenario_rules;
pub mod pve_set_bgm_action;
pub mod pve_set_spawner_action;
pub mod pve_shield;
pub mod pve_spawn_wave_action;
pub mod pve_trigger;
pub mod pve_trigger_type;
pub mod pve_win_condition;
