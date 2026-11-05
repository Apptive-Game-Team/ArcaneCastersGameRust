use ac_sim::game::{
    domain::{
        game_session_data::GameSessionData,
        magic::{
            magic_registry::MagicRegistry,
            parser::database_magic_parser::{DatabaseMagicParser, MagicCatalog, MagicCatalogError},
        },
        object::{prefab::PrefabProvider, vector3::Vector3},
        parameters::{MapParameterSource, Parameters},
        player_data::PlayerData,
        session_object::{FrameSink, SessionConfig, SessionObject},
    },
    dto::{
        Master,
        frame_message::FrameMessage,
        input::{input_result_code::InputResultCode, magic_use_request_dto::MagicUseRequestDto},
        magic_info_dto::MagicInfoDto,
    },
    service::{
        game_context::{DefaultHooks, GameContext},
        game_loop::{GameLoop, GameLoopHandle},
        game_timer::{Clock, GameTimer},
        mana_charger::ManaCharger,
        session_hooks::NoSessionHooks,
        word_online_loop::{NoBotSystem, PvpLoopHooks, WordOnlineLoop},
    },
    util::random::JavaRandom,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::{
    cell::Cell,
    io::{self, BufRead, Write},
    rc::Rc,
    sync::Arc,
};
static SIM_FAILED: AtomicBool = AtomicBool::new(false);
static NEXT_ROOT_TOKEN: AtomicU64 = AtomicU64::new(1);

#[cfg(target_os = "linux")]
mod fork_branch;

#[derive(Deserialize, Clone)]
struct Data {
    parameters: Vec<(String, String, f64)>,
    magics: Vec<MagicInfoDto>,
    magic_ids: Vec<i64>,
    scenarios: Vec<Scenario>,
    server_revision: String,
}
struct Catalog(Vec<MagicInfoDto>);
impl MagicCatalog for Catalog {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        self.0.clone()
    }
    fn find_user_magic_ids(
        &self,
        user: i64,
    ) -> Result<std::collections::HashSet<i64>, MagicCatalogError> {
        Ok(if user == 1 || user == 2 {
            self.0.iter().filter_map(|m| m.id).collect()
        } else {
            std::collections::HashSet::new()
        })
    }
}
struct Sink;
impl FrameSink for Sink {
    fn convert_and_send(&self, _: &str, _: FrameMessage<'_>) {}
}
struct SimClock(Cell<i64>);
impl Clock for SimClock {
    fn current_time_millis(&self) -> i64 {
        self.0.get()
    }
}
#[derive(Deserialize, serde::Serialize, Clone)]
struct Scenario {
    name: String,
    deck: Vec<i64>,
    opponent_deck: Vec<i64>,
    opponent_strategy: String,
    opponent_persona: Value,
    side: String,
    map: String,
    split: String,
}
struct Env {
    ctx: Rc<GameContext>,
    game: WordOnlineLoop,
    clock: Rc<SimClock>,
    steps: i32,
    hp: f64,
    max_mana: f64,
    ids: Vec<i64>,
    costs: Vec<i32>,
    ranges: Vec<f64>,
    parser: Arc<DatabaseMagicParser>,
    scenario: Scenario,
    seed: i64,
}
impl Env {
    fn new(data: &Data, seed: i64, scenario: Scenario) -> Result<Self, &'static str> {
        if !matches!(scenario.side.as_str(), "left" | "right")
            || !matches!(scenario.map.as_str(), "Grassland" | "River")
            || scenario.deck.len() != 15
            || scenario.opponent_deck.len() != 15
            || !scenario
                .deck
                .iter()
                .chain(&scenario.opponent_deck)
                .all(|id| data.magic_ids.contains(id))
            || scenario.opponent_strategy != "RULE"
        {
            return Err("invalid scenario/deck");
        }
        let mut source = MapParameterSource::new();
        for (o, k, v) in &data.parameters {
            source.insert(o, k, *v);
        }
        let params = Parameters::new(Arc::new(source));
        let registry = Arc::new(MagicRegistry::standard());
        let mut costs = Vec::new();
        for id in &data.magic_ids {
            let name = data
                .magics
                .iter()
                .find(|m| m.id == Some(*id))
                .ok_or("unknown magic id")?
                .name
                .as_ref()
                .ok_or("magic name required")?;
            if !registry.contains_bean(name) {
                return Err("unregistered magic");
            }
            costs.push(params.get_value(name.as_str(), "mana_cost") as i32);
        }
        let ranges = data
            .magic_ids
            .iter()
            .map(|id| {
                let m = data
                    .magics
                    .iter()
                    .find(|m| m.id == Some(*id))
                    .ok_or("unknown magic id")?;
                Ok(params.get_value(
                    m.name.as_ref().ok_or("magic name required")?.as_str(),
                    "range",
                ))
            })
            .collect::<Result<Vec<_>, &'static str>>()?;
        let hp = params.get_value("player", "hp");
        let max_mana = params.get_value("player", "max_mana");
        let state = GameSessionData::new(
            PlayerData::new(ManaCharger::new(&params)),
            PlayerData::new(ManaCharger::new(&params)),
        );
        let clock = Rc::new(SimClock(Cell::new(0)));
        let timer = GameTimer::new(&params, clock.clone());
        let ctx = GameContext::with_hooks(
            params,
            state,
            timer,
            Arc::new(PrefabProvider::standard()),
            Rc::new(DefaultHooks),
            Box::new(JavaRandom::new(seed)),
        );
        ctx.set_tick_rate(20).map_err(|_| "invalid tick rate")?;
        ctx.set_delta_time(0.05);
        let parser = Arc::new(DatabaseMagicParser::new(
            Arc::new(Catalog(data.magics.clone())),
            registry,
        ));
        ctx.set_magic_parser(parser.clone());
        let mut config = SessionConfig::new("offline-multi", 1, 2);
        config.random_seed = Some(seed);
        config.map = if scenario.map == "River" {
            ac_sim::game::domain::map::game_map::GameMap::River
        } else {
            ac_sim::game::domain::map::game_map::GameMap::Grassland
        };
        if scenario.side == "left" {
            config.left_user_cards = scenario.deck.clone();
            config.right_user_cards = scenario.opponent_deck.clone();
        } else {
            config.right_user_cards = scenario.deck.clone();
            config.left_user_cards = scenario.opponent_deck.clone();
        }
        let session = SessionObject::new(config, Arc::new(Sink));
        for user in [1, 2] {
            session.set_owned_magic_ids(user, data.magic_ids.iter().copied().collect());
        }
        let mut game = WordOnlineLoop::standard(
            GameLoop::new(GameLoopHandle::new(), ctx.clone(), Rc::new(NoSessionHooks)),
            Box::new(NoBotSystem),
            Box::new(PvpLoopHooks),
        );
        game.init(session, None);
        let mut env = Self {
            ctx,
            game,
            clock,
            steps: 0,
            hp,
            max_mana,
            ids: data.magic_ids.clone(),
            costs,
            ranges,
            parser,
            scenario,
            seed,
        };
        env.tick();
        assert!(env.hp_pair().0 > 0 && env.hp_pair().1 > 0);
        Ok(env)
    }
    fn left(&self) -> bool {
        self.scenario.side == "left"
    }
    fn tick(&mut self) {
        self.clock.0.set(self.clock.0.get() + 50);
        self.ctx.increment_frame_num();
        self.ctx.set_delta_time(0.05);
        self.game.update();
        assert!(
            !SIM_FAILED.load(Ordering::Relaxed),
            "simulation caught panic"
        );
    }
    fn hp_pair(&self) -> (i32, i32) {
        let s = self.ctx.get_game_session_data();
        let l = s.left_player_data.borrow().hp;
        let r = s.right_player_data.borrow().hp;
        if self.left() { (l, r) } else { (r, l) }
    }
    fn legal(&self, left: bool, index: usize) -> bool {
        let s = self.ctx.get_game_session_data();
        let p = if left {
            s.left_player_data.borrow()
        } else {
            s.right_player_data.borrow()
        };
        !self.ctx.get_result_checker().check_result()
            && self.steps < 660
            && p.valid_card_use(self.ids[index], self.costs[index])
    }
    fn grid_shape() -> (usize, usize) {
        (18, 10)
    }
    fn grid_len() -> usize {
        let (nx, nz) = Self::grid_shape();
        nx * nz
    }
    fn candidate(&self, left: bool, _index: usize, slot: usize) -> Vector3 {
        let (nx, nz) = Self::grid_shape();
        assert!(slot < nx * nz);
        let x = (slot / nz) as f32 * 18.0 / (nx - 1) as f32;
        let z = (slot % nz) as f32 * 10.0 / (nz - 1) as f32;
        Vector3::new(if left { x } else { 18.0 - x }, 0.0, z)
    }
    fn terrain_rows(&self) -> Vec<Vec<bool>> {
        (0..18)
            .map(|x| {
                (0..10)
                    .map(|z| self.ctx.get_terrain().is_water(x, z))
                    .collect()
            })
            .collect()
    }
    fn candidate_rows(&self, left: bool) -> Vec<Value> {
        self.ids
            .iter()
            .enumerate()
            .flat_map(|(i, id)| {
                (0..Self::grid_len()).map(move |slot| {
                    let p = self.candidate(left, i, slot);
                    json!({"magic_id":id,"slot":slot,"x":p.x,"z":p.z})
                })
            })
            .collect()
    }
    fn legal_at(&self, left: bool, index: usize, slot: usize) -> bool {
        if !self.legal(left, index) {
            return false;
        }
        let master = if left {
            Master::LeftPlayer
        } else {
            Master::RightPlayer
        };
        let Some(origin) = self
            .ctx
            .find_player_game_object(master)
            .map(|o| o.get_position())
        else {
            return false;
        };
        let point = self.candidate(left, index, slot);
        if origin.distance(point) > self.ranges[index] {
            return false;
        }
        let magic = self.parser.get_magic(self.ids[index]).unwrap();
        // 격자 밖으로 스냅되는 입력을 제외해 실제 시전 좌표와 격자 좌표를 일치시킵니다.
        !ac_sim::game::service::cast_placement::is_blocked(&self.ctx, &magic, point)
    }
    fn cast_at(&self, left: bool, index: usize, target: Vector3) -> bool {
        let r = self.ctx.get_magic_input_handler().unwrap().handle_input(
            &self.ctx,
            if left { 1 } else { 2 },
            &MagicUseRequestDto {
                r#type: Some("useMagic".into()),
                magic_id: self.ids[index],
                id: self.steps,
                position: Some(target),
            },
        );
        r.valid && r.result_code == InputResultCode::Success
    }
    fn outcome(&self) -> f64 {
        match self.ctx.get_result_checker().get_loser() {
            Some(Master::LeftPlayer) => {
                if self.left() {
                    -1.0
                } else {
                    1.0
                }
            }
            Some(Master::RightPlayer) => {
                if self.left() {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => 0.0,
        }
    }
    fn observe_side(&self, left: bool, reward: f64, casts: i32) -> Value {
        self.observe_side_with_static(left, reward, casts, true)
    }
    fn observe_side_with_static(
        &self,
        left: bool,
        reward: f64,
        casts: i32,
        include_static: bool,
    ) -> Value {
        self.game.base().build_snapshot();
        let s = self.ctx.get_game_session_data();
        let own = if left {
            s.left_player_data.borrow()
        } else {
            s.right_player_data.borrow()
        };
        let pair = self.hp_pair();
        let (hp, enemy_hp) = if left == self.left() {
            pair
        } else {
            (pair.1, pair.0)
        };
        let done = self.ctx.get_result_checker().check_result();
        let duration = self.ctx.get_game_timer().get_duration() as f64 / 1000.0;
        let elapsed = self.clock.0.get() as f64 / 1000.0;
        let mut obs = vec![
            hp as f64 / self.hp,
            enemy_hp as f64 / self.hp,
            own.mana as f64 / self.max_mana,
            elapsed / duration,
        ];
        let mut mask = vec![true];
        for (i, id) in self.ids.iter().enumerate() {
            obs.push(own.cards.iter().filter(|v| *v == id).count() as f64 / 6.0);
            mask.extend((0..Self::grid_len()).map(|slot| self.legal_at(left, i, slot)));
        }
        self.game.base().build_snapshot();
        let snapshot = self.game.base().get_last_snapshot(if left { 1 } else { 2 });
        let mut state = json!({"rule_stats":{"accepted":0,"attempts":0,"decisions":0,"think_calls":0},"objects":snapshot.objects,
            "policy_state":{"own":{"hp":hp,"mana":own.mana,"max_mana":self.max_mana,"cards":own.cards},
              "public":{"initial_hp":self.hp,"opponent_hp":enemy_hp,"elapsed_seconds":elapsed,"duration_seconds":duration,"map":self.scenario.map,"side":if left {"left"} else {"right"}}},
            "obs":obs,"mask":mask,"reward":reward,"terminated":done,"truncated":self.steps>=660 && !done,
            "hp":[hp,enemy_hp],"steps":self.steps,"casts":casts,"outcome":if left==self.left(){self.outcome()}else{-self.outcome()}});
        if include_static {
            let mut scenario = self.scenario.clone();
            if left != self.left() {
                std::mem::swap(&mut scenario.deck, &mut scenario.opponent_deck);
            }
            scenario.side = if left { "left".into() } else { "right".into() };
            scenario.opponent_strategy = "FROZEN_LEARNED_POLICY".into();
            state["observation_schema"] = json!("public-grid-v7");
            state["environment_version"] = json!("server-grid-selfplay-v7");
            state["grid_shape"] = json!(Self::grid_shape());
            state["candidates"] = json!(self.candidate_rows(left));
            state["terrain"] = json!(self.terrain_rows());
            state["magic_ids"] = json!(self.ids);
            state["scenario"] = json!(scenario);
            state["seed"] = json!(self.seed);
        }
        state
    }
    fn observe(&self, reward: f64, casts: i32, opponent_casts: i32) -> Value {
        let mut state = self.observe_side(self.left(), reward, casts);
        state["opponent_state"] = self.observe_side(!self.left(), -reward, opponent_casts);
        state
    }
    fn step(&mut self, action: usize, opponent_action: usize) -> Value {
        self.step_with_static(action, opponent_action, true)
    }
    fn step_with_static(
        &mut self,
        action: usize,
        opponent_action: usize,
        include_static: bool,
    ) -> Value {
        assert!(
            action <= self.ids.len() * Self::grid_len()
                && opponent_action <= self.ids.len() * Self::grid_len()
        );
        assert!(!self.ctx.get_result_checker().check_result() && self.steps < 660);
        let before = self.hp_pair();
        // 두 정책은 같은 관측 시점에서 선택하며 좌표와 합법성을 적용 전에 고정합니다.
        let mut requests = Vec::new();
        for (left, a) in [(self.left(), action), (!self.left(), opponent_action)] {
            if a > 0 {
                let index = (a - 1) / Self::grid_len();
                let z = (a - 1) % Self::grid_len();
                assert!(self.legal_at(left, index, z), "masked illegal action");
                requests.push((left, index, self.candidate(left, index, z)));
            }
        }
        // 같은 틱에 양쪽 입력을 넣고 물리 진영 기준 적용 순서를 번갈아 사용합니다.
        requests.sort_by_key(|(left, _, _)| *left == (self.steps % 2 == 0));
        for (left, index, target) in requests {
            assert!(self.cast_at(left, index, target), "legal action rejected");
        }
        for _ in 0..10 {
            self.tick();
            if self.ctx.get_result_checker().check_result() {
                break;
            }
        }
        self.steps += 1;
        let after = self.hp_pair();
        let mut reward = ((before.1 - after.1) - (before.0 - after.0)) as f64 / self.hp;
        if self.ctx.get_result_checker().check_result() {
            reward += self.outcome();
        }
        if include_static {
            self.observe(
                reward,
                i32::from(action > 0),
                i32::from(opponent_action > 0),
            )
        } else {
            let mut state =
                self.observe_side_with_static(self.left(), reward, i32::from(action > 0), false);
            state["opponent_state"] = self.observe_side_with_static(
                !self.left(),
                -reward,
                i32::from(opponent_action > 0),
                false,
            );
            state
        }
    }
}
// Linux는 전체 Rc 그래프를 COW로 분기하고, 다른 플랫폼은 검증한 이력을 재실행합니다.
struct SearchSession<'a> {
    #[cfg(any(not(target_os = "linux"), test))]
    data: &'a Data,
    #[cfg(any(not(target_os = "linux"), test))]
    scenario: usize,
    #[cfg(any(not(target_os = "linux"), test))]
    seed: i64,
    env: Env,
    #[cfg(any(not(target_os = "linux"), test))]
    initial: Value,
    current: Value,
    #[cfg(any(not(target_os = "linux"), test))]
    history: Vec<([usize; 2], u64)>,
    root_token: u64,
    _data_lifetime: std::marker::PhantomData<&'a Data>,
}

#[cfg(any(not(target_os = "linux"), test))]
fn fingerprint(state: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    state.to_string().hash(&mut hasher);
    hasher.finish()
}

fn checked_step(env: &mut Env, state: &Value, actions: [usize; 2]) -> Result<Value, &'static str> {
    check_actions(state, actions)?;
    Ok(env.step(actions[0], actions[1]))
}

fn check_actions(state: &Value, actions: [usize; 2]) -> Result<(), &'static str> {
    if state["terminated"] == true || state["truncated"] == true {
        return Err("episode ended");
    }
    for (view, action) in [(state, actions[0]), (&state["opponent_state"], actions[1])] {
        if view["mask"].get(action).and_then(Value::as_bool) != Some(true) {
            return Err("illegal action");
        }
    }
    Ok(())
}

impl<'a> SearchSession<'a> {
    fn new(data: &'a Data, scenario: usize, seed: i64) -> Result<Self, &'static str> {
        let setup = data
            .scenarios
            .get(scenario)
            .ok_or("unknown scenario")?
            .clone();
        let env = Env::new(data, seed, setup)?;
        let initial = env.observe(0., 0, 0);
        Ok(Self {
            #[cfg(any(not(target_os = "linux"), test))]
            data,
            #[cfg(any(not(target_os = "linux"), test))]
            scenario,
            #[cfg(any(not(target_os = "linux"), test))]
            seed,
            env,
            current: initial.clone(),
            #[cfg(any(not(target_os = "linux"), test))]
            initial,
            #[cfg(any(not(target_os = "linux"), test))]
            history: Vec::new(),
            root_token: NEXT_ROOT_TOKEN.fetch_add(1, Ordering::Relaxed),
            _data_lifetime: std::marker::PhantomData,
        })
    }

    fn advance(&mut self, actions: [usize; 2]) -> Result<(), &'static str> {
        let next = checked_step(&mut self.env, &self.current, actions)?;
        #[cfg(any(not(target_os = "linux"), test))]
        self.history.push((actions, fingerprint(&next)));
        self.current = next;
        self.root_token = NEXT_ROOT_TOKEN.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    #[cfg(test)]
    fn step(&mut self, actions: [usize; 2]) -> Result<Value, &'static str> {
        self.advance(actions)?;
        Ok(self.current.clone())
    }

    fn observe(&self) -> Value {
        let mut state = self.current.clone();
        if cfg!(target_os = "linux") {
            state["root_token"] = json!(self.root_token);
        }
        state
    }

    #[cfg(target_os = "linux")]
    fn branch_fork(&mut self, token: u64, actions: &[[usize; 2]]) -> Result<Value, String> {
        if token != self.root_token {
            return Err("stale or unknown root_token".into());
        }
        if actions.len() > 8 {
            return Err("branch depth exceeds 8".into());
        }
        // fork 함수의 child 경로만 이 mutable Env를 갱신합니다. 부모의 그래프는 COW로 보존됩니다.
        let root_token = self.root_token;
        fork_branch::run(|| {
            let mut states = Vec::with_capacity(actions.len());
            for joint in actions {
                let before = states.last().unwrap_or(&self.current);
                check_actions(before, *joint).map_err(str::to_owned)?;
                // 고정 후보·지도·덱 정보를 다시 만들거나 IPC로 반복 전송하지 않습니다.
                states.push(self.env.step_with_static(joint[0], joint[1], false));
            }
            let mut response = json!({"root_token": root_token, "replayed_steps": 0,
                "observation_format": "root-static-delta-v1", "branch_backend": "fork", "search_information": "full-state-oracle-v1"});
            response["states"] = Value::Array(states);
            Ok(response)
        })
    }

    #[cfg(any(not(target_os = "linux"), test))]
    fn branch(&self, actions: &[[usize; 2]]) -> Result<Value, &'static str> {
        if actions.len() > 8 {
            return Err("branch depth exceeds 8");
        }
        let mut branch = Env::new(
            self.data,
            self.seed,
            self.data.scenarios[self.scenario].clone(),
        )?;
        let mut state = branch.observe(0., 0, 0);
        if state != self.initial {
            return Err("initial replay mismatch");
        }
        for (joint, expected) in &self.history {
            state = checked_step(&mut branch, &state, *joint)?;
            if fingerprint(&state) != *expected {
                return Err("transition replay mismatch");
            }
        }
        if state != self.current {
            return Err("root replay mismatch");
        }
        let mut states = Vec::new();
        for joint in actions {
            state = checked_step(&mut branch, &state, *joint)?;
            states.push(state.clone());
        }
        Ok(json!({"states": states, "root": self.current,
                  "replayed_steps": self.history.len(), "search_information": "full-state-oracle-v1"}))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::panic::set_hook(Box::new(|info| {
        SIM_FAILED.store(true, Ordering::Relaxed);
        eprintln!("{info}");
    }));
    let data: Data = serde_json::from_slice(&std::fs::read(
        std::env::args().nth(1).ok_or("data required")?,
    )?)?;
    if data.server_revision != "aa929c8079bf09ad62960eb0b07d4628f98d0284" {
        return Err("unsupported data server_revision".into());
    }
    let mut session: Option<SearchSession<'_>> = None;
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        if request["cmd"] == "close" {
            break;
        }
        let result: Result<Value, Box<dyn std::error::Error>> = (|| {
            Ok(match request["cmd"].as_str() {
                Some("reset") => {
                    let index = request["scenario"].as_u64().ok_or("scenario required")? as usize;
                    session = Some(SearchSession::new(
                        &data,
                        index,
                        request["seed"].as_i64().ok_or("seed required")?,
                    )?);
                    session.as_ref().ok_or("reset failed")?.observe()
                }
                Some("step") => {
                    let session = session.as_mut().ok_or("reset first")?;
                    session.advance([
                        request["action"].as_u64().ok_or("action required")? as usize,
                        request["opponent_action"]
                            .as_u64()
                            .ok_or("opponent_action required")? as usize,
                    ])?;
                    session.observe()
                }
                Some("observe") => session.as_ref().ok_or("reset first")?.observe(),
                Some("branch") => {
                    let actions: Vec<[usize; 2]> =
                        serde_json::from_value(request["actions"].clone())?;
                    #[cfg(target_os = "linux")]
                    {
                        let token = request["root_token"]
                            .as_u64()
                            .ok_or("root_token required")?;
                        session
                            .as_mut()
                            .ok_or("reset first")?
                            .branch_fork(token, &actions)?
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        session.as_ref().ok_or("reset first")?.branch(&actions)?
                    }
                }
                Some("audit") => {
                    let (protocol, backend) = if cfg!(target_os = "linux") {
                        ("fork-branch-v2", "fork")
                    } else {
                        ("replay-branch-v1", "replay")
                    };
                    json!({"environment_version":"server-grid-selfplay-v7","engine_pid":std::process::id(),"engine_base_revision":"aa929c8079bf09ad62960eb0b07d4628f98d0284","search_protocol":protocol,"branch_backend":backend,"observation_format":if cfg!(target_os="linux"){"root-static-delta-v1"}else{"full"},"search_information":"full-state-oracle-v1","automatic_rule_actions":false,"frames_per_step":10,"tick_hz":20,"both_actions_required":true,"max_branch_depth":8})
                }
                _ => return Err("unknown command".into()),
            })
        })();
        let result = result.unwrap_or_else(|error| json!({"error": error.to_string()}));
        println!("{}", serde_json::to_string(&result)?);
        io::stdout().flush()?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> Data {
        serde_json::from_slice(&std::fs::read(std::env::var("AC_RULE_DATA").unwrap()).unwrap())
            .unwrap()
    }
    #[test]
    #[ignore = "AC_RULE_DATA public fixture required"]
    fn public_views_masks_and_mirrors() {
        let data = data();
        for scenario in data.scenarios.iter().filter(|s| s.split == "train").take(4) {
            let env = Env::new(&data, 42, scenario.clone()).unwrap();
            for left in [true, false] {
                let before = env.observe_side(left, 0., 0);
                assert_eq!(
                    before["policy_state"]["public"]["side"],
                    if left { "left" } else { "right" }
                );
                assert_eq!(
                    before["mask"].as_array().unwrap().len(),
                    1 + data.magic_ids.len() * Env::grid_len()
                );
                let sd = env.ctx.get_game_session_data();
                let (mana, cards) = {
                    let mut p = if left {
                        sd.right_player_data.borrow_mut()
                    } else {
                        sd.left_player_data.borrow_mut()
                    };
                    let old = (p.mana, p.cards.clone());
                    p.mana = 999;
                    p.cards = vec![999; 6];
                    old
                };
                assert_eq!(before, env.observe_side(left, 0., 0));
                {
                    let mut p = if left {
                        sd.right_player_data.borrow_mut()
                    } else {
                        sd.left_player_data.borrow_mut()
                    };
                    p.mana = mana;
                    p.cards = cards;
                }
            }
            let both = env.observe(0., 0, 0);
            assert_ne!(
                both["policy_state"]["public"]["side"],
                both["opponent_state"]["policy_state"]["public"]["side"]
            );
            assert_eq!(both["hp"][0], both["opponent_state"]["hp"][1]);
            assert_eq!(
                both["candidates"][0]["x"].as_f64().unwrap()
                    + both["opponent_state"]["candidates"][0]["x"]
                        .as_f64()
                        .unwrap(),
                18.
            );
        }
    }
    #[test]
    #[ignore = "AC_RULE_DATA public fixture required"]
    fn simultaneous_legal_actions_and_no_automatic_rule() {
        let data = data();
        for scenario in data
            .scenarios
            .iter()
            .filter(|s| s.split == "train")
            .step_by(7)
            .take(4)
        {
            let mut env = Env::new(&data, 313, scenario.clone()).unwrap();
            let mut state = env.observe(0., 0, 0);
            for k in 0..80 {
                let choose = |s: &Value| {
                    let mask = s["mask"].as_array().unwrap();
                    (1..mask.len())
                        .cycle()
                        .skip(k)
                        .take(mask.len())
                        .find(|i| mask[*i].as_bool() == Some(true))
                        .unwrap_or(0)
                };
                let a = choose(&state);
                let b = choose(&state["opponent_state"]);
                state = env.step(a, b);
                assert_eq!(
                    state["reward"].as_f64().unwrap(),
                    -state["opponent_state"]["reward"].as_f64().unwrap()
                );
                if state["terminated"] == true || state["truncated"] == true {
                    break;
                }
            }
        }
    }

    #[test]
    #[ignore = "AC_RULE_DATA public fixture required"]
    fn grid_mirrors_and_empty_mask_keeps_wait() {
        let data = data();
        let env = Env::new(&data, 42, data.scenarios[0].clone()).unwrap();
        for slot in 0..Env::grid_len() {
            let a = env.candidate(true, 0, slot);
            let b = env.candidate(false, 0, slot);
            assert!((a.x + b.x - 18.0).abs() < 1e-5);
            assert_eq!(a.z, b.z);
            assert!((0.0..=18.0).contains(&a.x) && (0.0..=10.0).contains(&a.z));
        }
        env.ctx
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .cards
            .clear();
        let obs = env.observe_side(true, 0., 0);
        let mask = obs["mask"].as_array().unwrap();
        assert_eq!(mask[0], true);
        assert!(mask[1..].iter().all(|v| v == false));
    }

    #[test]
    #[ignore = "AC_RULE_DATA public fixture required"]
    fn legal_grid_points_are_accepted_by_real_server() {
        let data = data();
        for map in ["Grassland", "River"] {
            for left in [true, false] {
                for index in 0..data.magic_ids.len() {
                    let mut scenario = data.scenarios[0].clone();
                    scenario.map = map.into();
                    let env = Env::new(&data, 42, scenario).unwrap();
                    {
                        let sd = env.ctx.get_game_session_data();
                        let mut player = if left {
                            sd.left_player_data.borrow_mut()
                        } else {
                            sd.right_player_data.borrow_mut()
                        };
                        player.cards = vec![data.magic_ids[index]];
                        player.mana = 10000;
                    }
                    for slot in 0..Env::grid_len() {
                        if env.legal_at(left, index, slot) {
                            let point = env.candidate(left, index, slot);
                            assert!(env.cast_at(left, index, point));
                            break;
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "AC_RULE_DATA public fixture required"]
    fn replay_branches_match_future_and_preserve_live_session() {
        let mut data = data();
        for map in ["Grassland", "River"] {
            data.scenarios[0].map = map.into();
            for side in ["left", "right"] {
                data.scenarios[0].side = side.into();
                let mut session = SearchSession::new(&data, 0, 313).unwrap();
                for _ in 0..12 {
                    let before = session.current.clone();
                    let choose = |view: &Value| {
                        view["mask"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, legal)| **legal == true)
                            .map_or(0, |(i, _)| i)
                    };
                    let joint = [choose(&before), choose(&before["opponent_state"])];
                    let future = session.branch(&[joint]).unwrap();
                    assert_eq!(session.current, before);
                    assert_eq!(session.branch(&[joint]).unwrap(), future);
                    let actual = session.step(joint).unwrap();
                    assert_eq!(actual, future["states"][0]);
                    if actual["terminated"] == true {
                        break;
                    }
                }
                assert!(session.branch(&[[usize::MAX, 0]]).is_err());
                assert!(session.branch(&[[0, 0]; 9]).is_err());
                let before = session.current.clone();
                assert!(session.step([usize::MAX, 0]).is_err());
                assert_eq!(session.current, before);
                session.history[0].1 ^= 1;
                assert_eq!(
                    session.branch(&[]).unwrap_err(),
                    "transition replay mismatch"
                );
            }
        }
    }
}
