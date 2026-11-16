use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use ac_sim::game::config::game_config::player_position;
use ac_sim::game::domain::game_session_data::GameSessionData;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::{
    prefab_provider::PrefabProvider, prefab_type::PrefabType,
};
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::domain::player_data::PlayerData;
use ac_sim::game::domain::session_object::{FrameSink, SessionConfig, SessionObject};
use ac_sim::game::dto::Master;
use ac_sim::game::dto::frame::snapshot_object_dto::SnapshotObjectDto;
use ac_sim::game::dto::frame_message::FrameMessage;
use ac_sim::game::service::cast_placement;
use ac_sim::game::service::game_context::{GameContext, GameContextHooks};
use ac_sim::game::service::game_timer::{GameTimer, SystemClock};
use ac_sim::game::service::mana_charger::ManaCharger;
use ac_sim::game::service::objects_info_dto_builder::ObjectsInfoDtoBuilder;
use ac_sim::game::service::result_checker::StandardResultChecker;
use ac_sim::game::service::system::game_object_add_remote_system::GameObjectAddRemoteSystem;
use ac_sim::game::service::system::game_object_state_initial_system::GameObjectStateInitialSystem;
use ac_sim::game::service::system::game_system::GameSystem;
use ac_sim::game::service::system::physic_system::PhysicSystem;
use ac_sim::game::util::{random::JavaRandom, snapshot_mapper};
use anyhow::{Result, ensure};
use serde::Serialize;

use super::model::{Cast, Patch, Scenario, Snapshot, validate_position};
use crate::preview::preview_capture::{DT, PreviewFrame};
use crate::preview::preview_parameters::PreviewParameters;

struct Hooks;
impl GameContextHooks for Hooks {
    fn before_create_game_object(&self, context: &GameContext) {
        let data = context.get_game_session_data();
        assert!(
            data.game_objects_ref().len() + data.game_objects_to_add_len() < 512,
            "balance object limit exceeded"
        );
    }
    fn on_object_initialization_failed(&self, _: &GameObjectRef, failure: &str) {
        panic!("balance prefab initialization failed: {failure}");
    }
}

struct DiscardFrames;
impl FrameSink for DiscardFrames {
    fn convert_and_send(&self, _: &str, _: FrameMessage<'_>) {}
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CastResult {
    pub command: Cast,
    pub success: bool,
    pub cost: i32,
    pub error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BodyRecord {
    pub id: i32,
    pub prefab: String,
    pub side: Master,
    pub first_tick: u32,
    pub removed_tick: Option<u32>,
    pub last_hp: i32,
    pub hp_seconds: f64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub player_hp: [i32; 2],
    pub mana: [i32; 2],
    pub mana_spent: [i32; 2],
    pub units_alive: [usize; 2],
    pub unit_hp: [i32; 2],
    pub fixture_count: usize,
    pub cumulative_damage: Option<i64>,
    pub cumulative_healing: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub scenario: Scenario,
    pub patch_id: String,
    pub overrides: BTreeMap<String, f64>,
    pub seed: i64,
    pub tick: u32,
    pub metrics: Metrics,
    pub bodies: Vec<BodyRecord>,
    pub casts: Vec<CastResult>,
    pub parameter_reads: BTreeMap<String, f64>,
    pub unused_overrides: Vec<String>,
    pub frames: Vec<PreviewFrame>,
}

pub struct Battle {
    pub context: Rc<GameContext>,
    pub scenario: Scenario,
    pub patch_id: String,
    pub seed: i64,
    pub tick: u32,
    pub human_left: bool,
    pub frames: Vec<PreviewFrame>,
    parameters: Arc<PreviewParameters>,
    overrides: BTreeMap<String, f64>,
    magics: BTreeMap<String, Arc<BoundMagic>>,
    casts: Vec<CastResult>,
    spent: [i32; 2],
    bodies: BTreeMap<i32, BodyRecord>,
    frame_bytes: usize,
}

impl Battle {
    pub fn new(
        snapshot: &Snapshot,
        scenario: Scenario,
        patch: Option<&Patch>,
        seed: i64,
        human_left: bool,
    ) -> Result<Self> {
        let overrides = patch.map(|p| p.overrides.clone()).unwrap_or_default();
        let mut values = snapshot.values.clone();
        values.extend(overrides.clone());
        let parameters = Arc::new(PreviewParameters::new(values));
        let sim_parameters = Parameters::new(parameters.clone());
        let charger = ManaCharger::new(&sim_parameters);
        let mut left = PlayerData::new(charger.clone());
        let mut right = PlayerData::new(charger);
        left.mana = scenario.starting_mana;
        right.mana = scenario.starting_mana;
        let context = GameContext::with_hooks(
            sim_parameters,
            GameSessionData::new(left, right),
            GameTimer::with_durations(180_000, 60_000, Rc::new(SystemClock)),
            Arc::new(PrefabProvider::standard()),
            Rc::new(Hooks),
            Box::new(JavaRandom::new(seed)),
        );
        let parser = Arc::new(DatabaseMagicParser::new(
            Arc::new(snapshot.clone()),
            Arc::new(MagicRegistry::standard()),
        ));
        let magics: BTreeMap<_, _> = parser
            .get_all_magics()
            .into_iter()
            .map(|m| (m.name.clone(), m))
            .collect();
        for name in &scenario.allowed_magics {
            ensure!(magics.contains_key(name), "unregistered magic: {name}");
        }
        context.set_magic_parser(parser);
        context.set_result_checker(Rc::new(StandardResultChecker::new(SessionObject::new(
            SessionConfig::new("balance-local", 1, 2),
            Arc::new(DiscardFrames),
        ))));
        context.set_objects_info_dto_builder(Rc::new(ObjectsInfoDtoBuilder::new()));
        context.set_delta_time(DT);
        for side in [Master::LeftPlayer, Master::RightPlayer] {
            if let Some(position) = player_position(side) {
                GameObject::new(side, PrefabType::Player, position, &context);
            }
        }
        GameObject::new(
            Master::None,
            PrefabType::Wall,
            ac_sim::game::domain::object::vector3::Vector3::ZERO,
            &context,
        );
        for f in &scenario.fixtures {
            GameObject::new(f.side, f.prefab, f.position, &context);
        }
        GameObjectAddRemoteSystem.update(&context);
        let mut battle = Self {
            context,
            scenario,
            patch_id: patch.map_or("baseline", |p| &p.id).to_string(),
            seed,
            tick: 0,
            human_left,
            frames: Vec::new(),
            parameters,
            overrides,
            magics,
            casts: Vec::new(),
            spent: [0; 2],
            bodies: BTreeMap::new(),
            frame_bytes: 0,
        };
        battle.observe_bodies(false);
        battle.capture()?;
        Ok(battle)
    }

    pub fn finished(&self) -> bool {
        let data = self.context.get_game_session_data();
        self.tick >= self.scenario.duration_ticks
            || data.left_player_data.borrow().hp <= 0
            || data.right_player_data.borrow().hp <= 0
    }

    pub fn cast(&mut self, mut command: Cast) -> Result<()> {
        ensure!(self.casts.len() < 1024, "cast limit exceeded");
        command.tick = self.tick;
        let result = self.execute_cast(&command);
        let (cost, error) = match &result {
            Ok(cost) => (*cost, None),
            Err(error) => (0, Some(error.to_string())),
        };
        self.casts.push(CastResult {
            command,
            success: result.is_ok(),
            cost,
            error,
        });
        result.map(|_| ())
    }

    fn execute_cast(&mut self, c: &Cast) -> Result<i32> {
        ensure!(!self.finished(), "battle finished");
        validate_position(c.position)?;
        let origin = player_position(c.side).ok_or_else(|| anyhow::anyhow!("invalid side"))?;
        ensure!(
            self.scenario.allowed_magics.contains(&c.magic),
            "magic not allowed"
        );
        let magic = self
            .magics
            .get(&c.magic)
            .ok_or_else(|| anyhow::anyhow!("unknown magic"))?;
        let p = self.context.get_parameters();
        let range = p.get_value(c.magic.as_str(), "range");
        ensure!(
            origin.distance(c.position) <= range + 0.01,
            "target out of range"
        );
        let position =
            cast_placement::resolve_spot(&self.context, magic, c.position, origin, range)
                .ok_or_else(|| anyhow::anyhow!("cannot place here"))?;
        let cost = p.get_value(c.magic.as_str(), "mana_cost") as i32;
        ensure!(cost >= 0, "negative mana cost");
        let data = self.context.get_game_session_data();
        let player = data
            .get_player_data(c.side)
            .ok_or_else(|| anyhow::anyhow!("invalid side"))?;
        ensure!(player.borrow_mut().spend_mana(cost), "insufficient mana");
        self.spent[if c.side == Master::LeftPlayer { 0 } else { 1 }] += cost;
        magic.run_with_origin(&self.context, c.side, Some(origin), position);
        GameObjectAddRemoteSystem.update(&self.context);
        Ok(cost)
    }

    pub fn step(&mut self) -> Result<()> {
        if self.finished() {
            return Ok(());
        }
        GameObjectStateInitialSystem.update(&self.context);
        let commands: Vec<_> = self
            .scenario
            .casts
            .iter()
            .filter(|c| c.tick == self.tick && !(self.human_left && c.side == Master::LeftPlayer))
            .cloned()
            .collect();
        for command in commands {
            let _ = self.cast(command);
        }
        self.observe_bodies(false);
        for object in self.context.get_active_game_objects() {
            object.update();
        }
        PhysicSystem::default().update(&self.context);
        GameObjectAddRemoteSystem.update(&self.context);
        for object in self.context.get_active_game_objects() {
            object.apply_update();
        }
        let data = self.context.get_game_session_data();
        for player in [&data.left_player_data, &data.right_player_data] {
            let mut player = player.borrow_mut();
            let mut charger = player.mana_charger.clone();
            charger.charge_mana(&mut player, DT);
            player.mana_charger = charger;
        }
        self.tick += 1;
        self.context.increment_frame_num();
        self.observe_bodies(true);
        self.capture()
    }

    fn capture(&mut self) -> Result<()> {
        let frame = PreviewFrame {
            time: f64::from(self.tick) * f64::from(DT),
            objects: self.context.get_objects_info_dto(),
            events: self.context.drain_events(),
        };
        self.frame_bytes += serde_json::to_vec(&frame)?.len();
        ensure!(
            self.frame_bytes <= 32 * 1024 * 1024,
            "balance frame limit exceeded"
        );
        self.frames.push(frame);
        Ok(())
    }

    fn observe_bodies(&mut self, integrate: bool) {
        let mut seen = HashSet::new();
        for object in self.context.get_active_game_objects() {
            if object.get_type() == PrefabType::Player {
                continue;
            }
            let Some(mob) = object.get_component::<dyn Mob>() else {
                continue;
            };
            seen.insert(object.get_id());
            let body = self
                .bodies
                .entry(object.get_id())
                .or_insert_with(|| BodyRecord {
                    id: object.get_id(),
                    prefab: object.get_type().name().to_string(),
                    side: object.get_master(),
                    first_tick: self.tick,
                    removed_tick: None,
                    last_hp: mob.get_hp(),
                    hp_seconds: 0.0,
                });
            body.last_hp = mob.get_hp();
            if integrate {
                body.hp_seconds += f64::from(mob.get_hp().max(0)) * f64::from(DT);
            }
        }
        for body in self.bodies.values_mut() {
            if !seen.contains(&body.id) && body.removed_tick.is_none() {
                body.removed_tick = Some(self.tick);
            }
        }
    }

    pub fn objects(&self) -> Vec<SnapshotObjectDto> {
        self.context
            .get_active_game_objects()
            .iter()
            .map(|o| snapshot_mapper::to_dto(o))
            .collect()
    }

    pub fn metrics(&self) -> Metrics {
        let data = self.context.get_game_session_data();
        let left = data.left_player_data.borrow();
        let right = data.right_player_data.borrow();
        let mut metrics = Metrics {
            player_hp: [left.hp, right.hp],
            mana: [left.mana, right.mana],
            mana_spent: self.spent,
            units_alive: [0; 2],
            unit_hp: [0; 2],
            fixture_count: self.scenario.fixtures.len(),
            cumulative_damage: None,
            cumulative_healing: None,
        };
        for body in self.bodies.values().filter(|b| b.removed_tick.is_none()) {
            let side = if body.side == Master::LeftPlayer {
                0
            } else {
                1
            };
            metrics.units_alive[side] += 1;
            metrics.unit_hp[side] += body.last_hp.max(0);
        }
        metrics
    }

    pub fn report(&self, record_frames: bool) -> RunReport {
        let reads = self.parameters.reads();
        RunReport {
            scenario: self.scenario.clone(),
            patch_id: self.patch_id.clone(),
            overrides: self.overrides.clone(),
            seed: self.seed,
            tick: self.tick,
            metrics: self.metrics(),
            bodies: self.bodies.values().cloned().collect(),
            casts: self.casts.clone(),
            unused_overrides: self
                .overrides
                .keys()
                .filter(|k| !reads.contains_key(*k))
                .cloned()
                .collect(),
            parameter_reads: reads,
            frames: if record_frames {
                self.frames.clone()
            } else {
                Vec::new()
            },
        }
    }
}

impl Drop for Battle {
    fn drop(&mut self) {
        let data = self.context.get_game_session_data();
        let objects = std::mem::take(&mut *data.game_objects().borrow_mut());
        let pending = data.take_game_objects_to_add();
        drop((objects, pending));
    }
}
