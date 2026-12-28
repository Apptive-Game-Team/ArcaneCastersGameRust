use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use ac_protocol::tutorial::{Command, State};
use ac_sim::component_interfaces;
use ac_sim::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use ac_sim::game::domain::game_session_data::GameSessionData;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::object::component::combat_death_listener::CombatDeathListener;
use ac_sim::game::domain::object::component::component::{Component, ComponentBase};
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::{
    prefab_provider::PrefabProvider, prefab_type::PrefabType,
};
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::parameter::{GameObjectKey, ParameterKey};
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::domain::player_data::PlayerData;
use ac_sim::game::domain::session_object::{FrameSink, SessionConfig, SessionObject};
use ac_sim::game::dto::Master;
use ac_sim::game::dto::frame::game_event_dto::GameEventDto;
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
use ac_sim::game::util::snapshot_mapper;
use axum::http::StatusCode;
use serde_json::{Value, json};

use super::tutorial_properties::TutorialProperties;
use super::{TutorialError, error};

pub const HELL: [&str; 5] = [
    "fire_shot",
    "rock_golem",
    "rock_mage",
    "wall_golem",
    "stone_gargoyle",
];
pub const NATURE: [&str; 5] = [
    "chain_lightning",
    "electric_spearman",
    "aqua_archer",
    "tree_golem",
    "thunder_spirit",
];
pub const STAGES: [&str; 7] = [
    "shot",
    "meteor",
    "tornado",
    "anti_air",
    "formation",
    "explosion", // 기존 클라이언트와 stage 식별자를 유지한다. 현재 내용은 공중 유닛 소환 실습이다.
    "final",
];
const DT: f32 = 1.0 / 20.0;
const TICK: Duration = Duration::from_millis(50);

struct TutorialContextHooks {
    max_objects: usize,
}
impl GameContextHooks for TutorialContextHooks {
    fn initialize_prefab(&self, context: &GameContext, object: &GameObjectRef) -> bool {
        let initializer = context
            .prefab_provider()
            .get(object.get_type())
            .expect("Missing tutorial prefab");
        initializer.initialize(object);
        true
    }
    fn before_create_game_object(&self, context: &GameContext) {
        let data = context.get_game_session_data();
        assert!(
            data.game_objects_ref().len() + data.game_objects_to_add_len() < self.max_objects,
            "Tutorial object limit exceeded"
        );
    }
    fn on_object_initialization_failed(&self, _object: &GameObjectRef, failure: &str) {
        panic!("Tutorial prefab initialization failed: {failure}");
    }
}

struct EnemyDeath {
    base: ComponentBase,
    defeated: Rc<RefCell<HashSet<i32>>>,
}
impl Component for EnemyDeath {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
    component_interfaces!(CombatDeathListener);
}
impl CombatDeathListener for EnemyDeath {
    fn on_combat_death(&self) {
        let id = self.game_object().get_id();
        self.defeated.borrow_mut().insert(id);
    }
}

// ResultChecker가 요구하는 값만 제공하며 세션 등록과 결과 저장에는 연결하지 않는다.
struct DiscardFrames;
impl FrameSink for DiscardFrames {
    fn convert_and_send(&self, _destination: &str, _message: FrameMessage<'_>) {}
}

pub struct TutorialBattle {
    id: String,
    owner_id: i64,
    faction: String,
    parameters: Parameters,
    prefabs: Arc<PrefabProvider>,
    magics: HashMap<String, Arc<BoundMagic>>,
    parser: Arc<DatabaseMagicParser>,
    limits: TutorialProperties,
    clock: Box<dyn Fn() -> Duration>,
    context: Option<Rc<GameContext>>,
    enemies: Rc<RefCell<HashSet<i32>>>,
    defeated: Rc<RefCell<HashSet<i32>>>,
    casts: HashSet<String>,
    commands: HashMap<String, Command>,
    history: VecDeque<(Value, usize)>,
    history_bytes: usize,
    stage: usize,
    revision: i32,
    frame: i32,
    stage_ticks: i32,
    wave: i32,
    cast_count: i32,
    status: &'static str,
    formation_ready: bool,
    last_time: Duration,
    remainder: Duration,
}

pub struct BattleSetup {
    pub parameters: Parameters,
    pub prefabs: Arc<PrefabProvider>,
    pub magics: HashMap<String, Arc<BoundMagic>>,
    pub parser: Arc<DatabaseMagicParser>,
    pub limits: TutorialProperties,
}

impl TutorialBattle {
    pub fn new(
        id: String,
        owner_id: i64,
        faction: String,
        setup: BattleSetup,
        clock: Box<dyn Fn() -> Duration>,
    ) -> Self {
        let mut battle = Self {
            id,
            owner_id,
            faction,
            parameters: setup.parameters,
            prefabs: setup.prefabs,
            magics: setup.magics,
            parser: setup.parser,
            limits: setup.limits,
            clock,
            context: None,
            enemies: Rc::default(),
            defeated: Rc::default(),
            casts: HashSet::new(),
            commands: HashMap::new(),
            history: VecDeque::new(),
            history_bytes: 0,
            stage: 0,
            revision: 0,
            frame: 0,
            stage_ticks: 0,
            wave: 0,
            cast_count: 0,
            status: "RUNNING",
            formation_ready: false,
            last_time: Duration::ZERO,
            remainder: Duration::ZERO,
        };
        battle.reset();
        battle
    }

    fn context(&self) -> Rc<GameContext> {
        self.context.as_ref().expect("tutorial context").clone()
    }
    fn starters(&self) -> &'static [&'static str; 5] {
        if self.faction == "HELL" {
            &HELL
        } else {
            &NATURE
        }
    }

    fn reset(&mut self) {
        self.dispose_context();
        self.enemies.borrow_mut().clear();
        self.defeated.borrow_mut().clear();
        self.casts.clear();
        self.cast_count = 0;
        self.formation_ready = false;
        self.wave = 0;
        self.stage_ticks = 0;
        self.remainder = Duration::ZERO;
        self.last_time = (self.clock)();
        self.status = "RUNNING";
        self.history.clear();
        self.history_bytes = 0;
        let data = GameSessionData::new(
            PlayerData::new(ManaCharger::new(&self.parameters)),
            PlayerData::new(ManaCharger::new(&self.parameters)),
        );
        let context = GameContext::new(
            self.parameters.clone(),
            data,
            GameTimer::with_durations(180_000, 60_000, Rc::new(SystemClock)),
            self.prefabs.clone(),
        );
        context.set_hooks(Rc::new(TutorialContextHooks {
            max_objects: self.limits.max_objects,
        }));
        context.set_magic_parser(self.parser.clone());
        context.set_result_checker(Rc::new(StandardResultChecker::new(SessionObject::new(
            SessionConfig::new(&self.id, self.owner_id, -1),
            Arc::new(DiscardFrames),
        ))));
        context.set_objects_info_dto_builder(Rc::new(ObjectsInfoDtoBuilder::new()));
        context.set_delta_time(DT);
        context.set_tick_rate(20).expect("valid tutorial tick rate");
        let enemies = self.enemies.clone();
        let defeated = self.defeated.clone();
        context.set_object_initializer(Some(Rc::new(move |object| {
            if Self::is_enemy(object) {
                let id = object.get_id();
                enemies.borrow_mut().insert(id);
                object.add_component(Rc::new(EnemyDeath {
                    base: ComponentBase::new(object),
                    defeated: defeated.clone(),
                }));
                object.flush_components();
            }
        })));
        self.context = Some(context.clone());
        GameObject::new(
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::new(1.0, 0.0, 5.0),
            &context,
        );
        GameObject::new(
            Master::RightPlayer,
            PrefabType::Player,
            Vector3::new(17.0, 0.0, 5.0),
            &context,
        );
        GameObject::new(Master::None, PrefabType::Wall, Vector3::ZERO, &context);
        let max_mana = context
            .get_game_session_data()
            .left_player_data
            .borrow()
            .mana_charger
            .max_mana();
        context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .mana = max_mana;
        if self.stage != 4 {
            self.spawn_wave();
        }
        GameObjectAddRemoteSystem.update(&context);
        self.capture();
    }

    fn allowed(&self) -> Vec<&'static str> {
        let s = self.starters();
        match self.stage {
            0 => vec![s[0]],
            1 if self.cast_count == 0 => vec!["meteor_shower"],
            1 => vec!["meteor_shower", s[0]],
            2 => vec!["tornado_strike"],
            3 => vec![s[2]],
            4 if self.formation_ready => vec![s[3], s[1]],
            4 => vec![s[3]],
            5 => vec![s[4]],
            _ => s.to_vec(),
        }
    }

    fn spawn_wave(&self) {
        let hell = self.faction == "HELL";
        match self.stage {
            0 if hell => {
                let context = self.context();
                let target = GameObject::new(
                    Master::RightPlayer,
                    PrefabType::VineSpirit,
                    Vector3::new(8.0, 0.0, 5.0),
                    &context,
                );
                let mob = target
                    .get_component::<dyn Mob>()
                    .expect("Tutorial shot target");
                let damage = context
                    .get_parameters()
                    .object(GameObjectKey::FireShot)
                    .int_value(ParameterKey::Damage);
                // 첫 조준 실습은 원소 상성 없이도 정확히 조준한 한 발로 끝낸다.
                mob.override_max_hp(mob.get_max_hp().min(damage));
            }
            0 => self.spawn(PrefabType::WaterSlime, 5, 8.0, 5.0, 0.35),
            1 => self.spawn(PrefabType::WaterSlime, 8, 5.5, 5.0, 0.4),
            2 => self.spawn(PrefabType::MiniRock, 6, 9.0, 5.0, 0.3),
            3 => self.spawn(PrefabType::BubbleSpirit, 1, 9.0, 5.0, 0.0),
            4 => self.spawn(PrefabType::MiniRock, 2, 10.0, 5.0, 0.5),
            5.. if self.stage == 5 || self.wave == 2 => self.spawn(
                if hell {
                    PrefabType::SeedSpirit
                } else {
                    PrefabType::EmberSpirit
                },
                if self.stage == 5 {
                    if hell { 8 } else { 6 }
                } else if hell {
                    6
                } else {
                    4
                },
                8.0,
                5.0,
                0.35,
            ),
            _ if self.wave == 0 => self.spawn(PrefabType::MiniRock, 2, 10.0, 5.0, 0.5),
            _ => self.spawn(PrefabType::BubbleSpirit, 1, 9.0, 5.0, 0.0),
        }
    }

    fn spawn(&self, prefab: PrefabType, count: i32, x: f32, z: f32, spacing: f32) {
        for i in 0..count {
            let height = if prefab == PrefabType::BubbleSpirit {
                self.context()
                    .get_parameters()
                    .object(ac_sim::game::domain::parameter::GameObjectKey::BubbleSpirit)
                    .spawn_height_or(AERIAL_MOB_INIT_HEIGHT)
            } else {
                0.0
            };
            GameObject::new(
                Master::RightPlayer,
                prefab,
                Vector3::new(
                    x + (i % 3) as f32 * spacing,
                    height,
                    z + ((i / 3) as f32 - (count - 1) as f32 / 6.0) * spacing,
                ),
                &self.context(),
            );
        }
    }

    pub fn command(&mut self, request: Command) -> Result<(), TutorialError> {
        if self.status == "CLOSED" {
            return Err(error(StatusCode::GONE, "Tutorial closed"));
        }
        self.advance();
        let id = request
            .command_id
            .as_deref()
            .filter(|id| !id.trim().is_empty() && id.encode_utf16().count() <= 64)
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Invalid command id"))?;
        if let Some(previous) = self.commands.get(id) {
            if previous != &request {
                return Err(error(StatusCode::CONFLICT, "Command id reused"));
            }
            return Ok(());
        }
        if self.commands.len() >= 1024 {
            return Err(error(
                StatusCode::TOO_MANY_REQUESTS,
                "Tutorial command limit reached",
            ));
        }
        if request.revision != self.revision {
            return Err(error(StatusCode::CONFLICT, "Tutorial step changed"));
        }
        match request.action.as_deref().unwrap_or("") {
            "CAST" => self.cast(
                request.magic.as_deref(),
                request.position.map(|p| Vector3::new(p.x, p.y, p.z)),
            )?,
            "NEXT" => {
                if self.status != "CLEARED" {
                    return Err(error(StatusCode::CONFLICT, "Step is not cleared"));
                }
                // 단계 식별자는 유지하고 각 진영의 지원 마법 실습만 거친다.
                self.stage = match self.stage {
                    0 if self.faction == "NATURE" => 2,
                    1 => 3,
                    _ => self.stage + 1,
                };
                self.revision += 1;
                self.reset();
            }
            "RETRY" => {
                if self.status != "FAILED" {
                    return Err(error(StatusCode::CONFLICT, "Step has not failed"));
                }
                self.revision += 1;
                self.reset();
            }
            _ => return Err(error(StatusCode::BAD_REQUEST, "Unknown tutorial command")),
        }
        self.commands.insert(id.to_string(), request);
        Ok(())
    }

    fn cast(&mut self, name: Option<&str>, position: Option<Vector3>) -> Result<(), TutorialError> {
        if self.status != "RUNNING" {
            return Err(error(StatusCode::CONFLICT, "Tutorial step is not running"));
        }
        let name = name
            .filter(|name| self.allowed().contains(name))
            .ok_or_else(|| {
                error(
                    StatusCode::BAD_REQUEST,
                    "Magic is not available in this step",
                )
            })?;
        let position = position
            .filter(|p| {
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.z.is_finite()
                    && p.y == 0.0
                    && (0.0..=18.0).contains(&p.x)
                    && (0.0..=10.0).contains(&p.z)
            })
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Invalid field position"))?;
        let magic = self
            .magics
            .get(name)
            .filter(|m| m.id > 0)
            .cloned()
            .ok_or_else(|| {
                error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Tutorial magic unavailable",
                )
            })?;
        let origin = Vector3::new(1.0, 0.0, 5.0);
        let range = self.parameters.get_value(name, "range");
        if origin.distance(position) > range + 0.01 {
            return Err(error(StatusCode::BAD_REQUEST, "Target is out of range"));
        }
        let context = self.context();
        let free = cast_placement::resolve_spot(&context, &magic, position, origin, range)
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Cannot place here"))?;
        let cost = self.parameters.get_value(name, "mana_cost") as i32;
        if cost < 0
            || !context
                .get_game_session_data()
                .left_player_data
                .borrow_mut()
                .spend_mana(cost)
        {
            return Err(error(StatusCode::BAD_REQUEST, "Insufficient mana"));
        }
        if catch_unwind(AssertUnwindSafe(|| {
            magic.run_with_origin(&context, Master::LeftPlayer, Some(origin), free);
            self.casts.insert(name.to_string());
            self.cast_count += 1;
            if self.stage == 4 && self.enemies.borrow().is_empty() {
                self.spawn_wave();
            }
            GameObjectAddRemoteSystem.update(&context);
            self.capture();
        }))
        .is_err()
        {
            self.status = "FAILED";
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Tutorial cast failed",
            ));
        }
        Ok(())
    }

    fn advance(&mut self) {
        let now = (self.clock)();
        let elapsed = now
            .saturating_sub(self.last_time)
            .min(Duration::from_millis(500));
        self.last_time = now;
        if self.status != "RUNNING" || self.cast_count == 0 {
            self.remainder = Duration::ZERO;
            return;
        }
        self.remainder += elapsed;
        while self.remainder >= TICK && self.status == "RUNNING" {
            self.remainder -= TICK;
            if catch_unwind(AssertUnwindSafe(|| self.tick())).is_err() {
                self.status = "FAILED";
            }
        }
    }

    fn is_enemy(object: &GameObject) -> bool {
        object.get_master() == Master::RightPlayer
            && object.get_type() != PrefabType::Player
            && object.has_component::<dyn Mob>()
    }

    fn tick(&mut self) {
        self.stage_ticks += 1;
        let context = self.context();
        context.increment_frame_num();
        GameObjectStateInitialSystem.update(&context);
        for object in context.get_active_game_objects() {
            object.update();
        }
        PhysicSystem::default().update(&context);
        GameObjectAddRemoteSystem.update(&context);
        for object in context.get_active_game_objects() {
            object.apply_update();
        }
        let hp = {
            let mut left = context
                .get_game_session_data()
                .left_player_data
                .borrow_mut();
            let mut charger = left.mana_charger.clone();
            charger.charge_mana(&mut left, DT);
            left.mana_charger = charger;
            left.hp
        };
        if self.stage == 4 && !self.formation_ready {
            let tank = if self.faction == "HELL" {
                PrefabType::WallGolem
            } else {
                PrefabType::TreeGolem
            };
            self.formation_ready = context.get_active_game_objects().iter().any(|o| {
                o.get_master() == Master::LeftPlayer
                    && o.get_type() == tank
                    && o.get_component::<dyn Mob>()
                        .is_some_and(|mob| mob.get_hp() < mob.get_max_hp())
            });
        }
        if hp <= 0 || self.stage_ticks >= 2400 {
            self.status = "FAILED";
        } else if !self.enemies.borrow().is_empty()
            && self.defeated.borrow().is_superset(&self.enemies.borrow())
            && self.cast_count > 0
            && !context
                .get_active_game_objects()
                .iter()
                .any(|o| Self::is_enemy(o))
            && (self.stage != 4 || self.casts.contains(self.starters()[1]))
        {
            if self.stage == 6 && self.wave < 2 {
                self.wave += 1;
                self.spawn_wave();
                GameObjectAddRemoteSystem.update(&context);
            } else {
                self.status = if self.stage == 6 {
                    "COMPLETED"
                } else {
                    "CLEARED"
                };
            }
        }
        self.capture();
    }

    fn capture(&mut self) {
        self.frame += 1;
        let context = self.context();
        let entry = json!({"frame": self.frame, "tick": self.stage_ticks, "objects": context.get_objects_info_dto(), "events": context.drain_events::<GameEventDto>()});
        let bytes = entry.to_string().encode_utf16().count() * 2;
        self.history_bytes += bytes;
        self.history.push_back((entry, bytes));
        while self.history.len() > 100 || self.history_bytes > 1_000_000 {
            if let Some((_, bytes)) = self.history.pop_front() {
                self.history_bytes -= bytes;
            }
        }
    }

    pub fn state(&mut self, after_frame: i32) -> Result<State, TutorialError> {
        if self.status == "CLOSED" {
            return Err(error(StatusCode::GONE, "Tutorial closed"));
        }
        self.advance();
        let context = self.context();
        let objects = context.get_active_game_objects();
        let allowed = self.allowed();
        let recommended = if self.stage == 1 && self.cast_count > 0 {
            Some(self.starters()[0])
        } else if self.stage == 6 {
            None
        } else if self.stage == 4 {
            Some(self.starters()[if self.formation_ready { 1 } else { 3 }])
        } else {
            allowed.first().copied()
        };
        let target = objects
            .iter()
            .find(|o| Self::is_enemy(o) && !o.is_dying())
            .map(|o| o.get_position())
            .unwrap_or(Vector3::new(6.0, 0.0, 5.0));
        let mana = context
            .get_game_session_data()
            .left_player_data
            .borrow()
            .mana;
        Ok(State {
            battle_id: self.id.clone(),
            owner_id: self.owner_id,
            faction: self.faction.clone(),
            revision: self.revision,
            stage: STAGES[self.stage].to_string(),
            status: self.status.to_string(),
            wave: self.wave,
            mana,
            cards: allowed
                .iter()
                .filter_map(|name| self.magics.get(*name).map(|m| m.id))
                .collect(),
            recommended: recommended.map(str::to_string),
            target_x: target.x,
            target_z: target.z,
            remaining_seconds: (120 - self.stage_ticks / 20).max(0),
            frames: self
                .history
                .iter()
                .filter(|(entry, _)| entry["frame"].as_i64().unwrap_or(0) > after_frame as i64)
                .map(|(entry, _)| entry.clone())
                .collect(),
            snapshot: objects
                .iter()
                .map(|o| {
                    serde_json::to_value(snapshot_mapper::to_dto(o)).expect("serializable snapshot")
                })
                .collect(),
            last_frame: self.frame,
            tick: self.stage_ticks,
            tick_rate: 20,
        })
    }

    pub fn fail(&mut self) {
        self.status = "FAILED";
    }

    fn dispose_context(&mut self) {
        if let Some(context) = self.context.take() {
            let data = context.get_game_session_data();
            let mut objects = data.game_objects_snapshot();
            objects.extend(data.game_objects_to_add_snapshot());
            // 구간 교체와 종료는 전투 사망이 아니므로 사망 소환물을 만들지 않는다.
            for object in objects {
                object.discard();
            }
            data.game_objects().borrow_mut().clear();
            data.take_game_objects_to_add();
            context.drain_events::<GameEventDto>();
        }
    }
    pub fn close(&mut self) {
        self.status = "CLOSED";
        self.dispose_context();
        self.history.clear();
        self.commands.clear();
    }
}

impl Drop for TutorialBattle {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests;
