//! lockstep-v2 모델 요청의 wire 구조와 provider IO 연결.
//!
//! 클라이언트는 관측 시점에 고정한 정규 입력 payload만 보내고, provider·모델·URL·system prompt는 서버가 정한다.
//! 확정 기록에는 서버가 실제 IO에 사용한 payload의 hash만 남기므로 기존 입력/이력 용량 제한이 커지지 않는다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::bot::llm::llm_answer::LlmAnswer;
use crate::bot::llm::llm_bot_properties::{JEV_MODE_CARD, JEV_MODE_STANCE, LlmBotProperties};
use crate::bot::llm::llm_call_failure::LlmCallFailure;
use crate::bot::llm::llm_candidates::{Aim, LlmCandidates, Play, WAIT};
use crate::bot::llm::llm_decision_source::{KeySupplier, post};
use crate::bot::llm::llm_executor::LlmExecutor;
use crate::bot::llm::llm_http_client::LlmHttpClient;
use crate::bot::llm::llm_json::{LlmJson, LlmJsonMap};
use crate::bot::llm::llm_provider_client::LlmProviderClient;
use crate::bot::llm::llm_provider_health::LlmProviderHealth;

pub const SIMULATION_VERSION_MODEL: &str = "lockstep-v2";
pub const MAX_OPTIONS: usize = 17;
pub const MAX_OPTION_TEXT_LENGTH: usize = 1024;
pub const MAX_STATE_ENTRIES: usize = 16;
pub const MAX_STATE_JSON_LENGTH: usize = 8192;
pub const MAX_AIM_GROUPS: usize = 16;
pub const MAX_AIMS_PER_GROUP: usize = 8;
pub const MAX_PAYLOAD_BYTES: usize = 48 * 1024;
pub const MAX_REQUESTS_PER_BATCH: usize = 2;
pub const MAX_EVENTS_PER_FRAME: usize = 8;
pub const MAX_KEY_LENGTH: usize = 64;
pub const MAX_REASON_LENGTH: usize = 200;
pub const MAX_TICKS: u32 = 12_000;
const STEP_MILLIS: i64 = 50;
/// 확정 프레임 하나를 더 받을 여유다. 외부 응답은 관측 이후 아직 확정하지 않은 tick에 기록한다.
const TERMINAL_SLACK_TICKS: u32 = 2;

pub const CAST_POLICY: &str = "cast";
pub const STANCE_POLICY: &str = "stance";
pub const ACCEPTED: &str = "accepted";
pub const REJECTED: &str = "rejected";
pub const COMPLETED: &str = "completed";
pub const FAILED: &str = "failed";
pub const BACKED_OFF: &str = "backoff";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelOption {
    pub key: String,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelStateEntry {
    pub key: String,
    pub json: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelAimGroup {
    pub play_key: String,
    pub aims: Vec<ModelOption>,
}

/// 서버가 provider IO에 그대로 쓰는 정규 입력이다.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelRequestPayload {
    pub policy: String,
    pub criteria: Vec<ModelOption>,
    pub state: Vec<ModelStateEntry>,
    #[serde(default)]
    pub aims: Vec<ModelAimGroup>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelRequest {
    pub slot: usize,
    pub generation: i64,
    pub sequence: i64,
    pub observation_tick: u32,
    pub digest: String,
    pub payload_hash: String,
    pub payload: ModelRequestPayload,
}

/// 서버가 확정 프레임에 기록하는 모델 이벤트다. 사람 입력과 섞지 않는다.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelEvent {
    pub kind: String,
    pub slot: usize,
    pub generation: i64,
    pub sequence: i64,
    pub observation_tick: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_hash: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub terminal_tick: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub resume_tick: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// 초기 snapshot에 고정하는 모델 설정이다. key·secret·provider URL은 담지 않는다.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelPolicySnapshot {
    pub slot: usize,
    pub brain_type: String,
    /// `PLAY`, `STANCE` 또는 `CARD`. OpenRouter는 언제나 `PLAY`다.
    pub mode: String,
    pub min_interval_ticks: u32,
    pub terminal_ticks: u32,
    /// 키를 읽을 수 없으면 규칙 brain으로 돌린다.
    pub fallback_to_rule: bool,
}

pub fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub fn valid_key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_KEY_LENGTH
        && value.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.' || c == b'-'
        })
}

fn count(bytes: &mut Vec<u8>, value: usize) {
    bytes.extend_from_slice(&(value as u32).to_be_bytes());
}

fn text(bytes: &mut Vec<u8>, value: &str) {
    count(bytes, value.len());
    bytes.extend_from_slice(value.as_bytes());
}

/// 클라이언트와 verifier가 같은 바이트를 얻는 정규 직렬화다.
/// 각 수는 4바이트 big endian, 각 문자열은 UTF-8 길이 4바이트 big endian 뒤에 그 바이트다.
pub fn canonical_payload(payload: &ModelRequestPayload) -> Vec<u8> {
    let mut bytes = Vec::new();
    text(&mut bytes, "lockstep-model-payload-v2");
    text(&mut bytes, &payload.policy);
    count(&mut bytes, payload.criteria.len());
    for option in &payload.criteria {
        text(&mut bytes, &option.key);
        text(&mut bytes, &option.text);
    }
    count(&mut bytes, payload.state.len());
    for entry in &payload.state {
        text(&mut bytes, &entry.key);
        text(&mut bytes, &entry.json);
    }
    count(&mut bytes, payload.aims.len());
    for group in &payload.aims {
        text(&mut bytes, &group.play_key);
        count(&mut bytes, group.aims.len());
        for option in &group.aims {
            text(&mut bytes, &option.key);
            text(&mut bytes, &option.text);
        }
    }
    bytes
}

pub fn payload_hash(payload: &ModelRequestPayload) -> String {
    format!("{:x}", Sha256::digest(canonical_payload(payload)))
}

impl ModelRequest {
    /// 신원과 정규 payload를 검사한다. 진짜 관측 digest에 다른 provider 입력을 붙일 수 없다.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.slot > 1
            || self.generation < 0
            || self.sequence < 0
            || self.observation_tick == 0
            || self.observation_tick >= MAX_TICKS
        {
            return Err("invalid model request identity");
        }
        if !valid_digest(&self.digest) || !valid_digest(&self.payload_hash) {
            return Err("invalid model request digest");
        }
        validate_payload(&self.payload)?;
        if payload_hash(&self.payload) != self.payload_hash {
            return Err("model request payload does not match its hash");
        }
        Ok(())
    }
}

pub fn validate_payload(payload: &ModelRequestPayload) -> Result<(), &'static str> {
    if payload.policy != CAST_POLICY && payload.policy != STANCE_POLICY {
        return Err("unknown model request policy");
    }
    if payload.criteria.is_empty() || payload.criteria.len() > MAX_OPTIONS {
        return Err("invalid model request criteria");
    }
    if payload.state.is_empty() || payload.state.len() > MAX_STATE_ENTRIES {
        return Err("invalid model request state");
    }
    if payload.aims.len() > MAX_AIM_GROUPS {
        return Err("invalid model request aims");
    }
    let mut keys = std::collections::HashSet::new();
    for option in &payload.criteria {
        if !valid_key(&option.key)
            || option.text.is_empty()
            || option.text.len() > MAX_OPTION_TEXT_LENGTH
            || !keys.insert(option.key.as_str())
        {
            return Err("invalid model request option");
        }
    }
    let mut state_keys = std::collections::HashSet::new();
    for entry in &payload.state {
        if entry.key.is_empty()
            || entry.key.len() > MAX_KEY_LENGTH
            || entry.json.is_empty()
            || entry.json.len() > MAX_STATE_JSON_LENGTH
            || !state_keys.insert(entry.key.as_str())
        {
            return Err("invalid model state entry");
        }
    }
    let mut groups = std::collections::HashSet::new();
    for group in &payload.aims {
        if !valid_key(&group.play_key)
            || group.aims.len() < 2
            || group.aims.len() > MAX_AIMS_PER_GROUP
            || !groups.insert(group.play_key.as_str())
            || !keys.contains(group.play_key.as_str())
        {
            return Err("invalid model aim group");
        }
        let mut aim_keys = std::collections::HashSet::new();
        for option in &group.aims {
            if !valid_key(&option.key)
                || option.text.is_empty()
                || option.text.len() > MAX_OPTION_TEXT_LENGTH
                || !aim_keys.insert(option.key.as_str())
            {
                return Err("invalid model aim option");
            }
        }
    }
    if canonical_payload(payload).len() > MAX_PAYLOAD_BYTES {
        return Err("model request payload too large");
    }
    Ok(())
}

/// 클라이언트가 고정한 선택지와 board 상태를 기존 provider body builder가 읽는 형태로 되돌린다.
/// 설명문과 state는 관측이 묶은 그대로이며 서버가 본문을 바꾸지 않는다.
pub fn to_candidates(payload: &ModelRequestPayload) -> LlmCandidates {
    let mut plays: Vec<(String, Play)> = Vec::new();
    let mut wait = None;
    for option in &payload.criteria {
        if option.key == WAIT {
            wait = Some(option.text.clone());
            continue;
        }
        let aims = payload
            .aims
            .iter()
            .find(|group| group.play_key == option.key)
            .map(|group| {
                group
                    .aims
                    .iter()
                    .map(|aim| {
                        (
                            aim.key.clone(),
                            Aim {
                                description: aim.text.clone(),
                                target: ac_sim::game::domain::object::vector3::Vector3::new(
                                    0.0, 0.0, 0.0,
                                ),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut play = Play::simple(
            0,
            &option.key,
            0,
            ac_sim::game::domain::object::vector3::Vector3::new(0.0, 0.0, 0.0),
        );
        play.description = option.text.clone();
        play.aims = aims;
        plays.push((option.key.clone(), play));
    }
    let mut state = LlmJsonMap::new();
    for entry in &payload.state {
        state.put(entry.key.as_str(), LlmJson::Raw(entry.json.clone()));
    }
    LlmCandidates::new(plays, wait, state)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct RequestKey {
    slot: usize,
    generation: i64,
    sequence: i64,
}

struct Accepted {
    observation_tick: u32,
    terminal_tick: u32,
    payload_hash: String,
    digest: String,
}

/// 끝난 요청의 신원 전체다. 재접속 재전송은 이 세 값이 모두 같아야 같은 요청으로 본다.
struct Settled {
    observation_tick: u32,
    payload_hash: String,
    digest: String,
}

/// 한 슬롯이 동시에 띄울 수 있는 요청과 그 간격이다. frozen 설정이 정한다.
#[derive(Clone, Default)]
struct SlotAdmission {
    generation: i64,
    next_sequence: i64,
    outstanding: Option<RequestKey>,
    last_request_tick: Option<u32>,
}

/// 요청 thread가 돌려주는 결과다. backoff 재개 시점은 drain에서 health clock으로 정한다.
struct Outcome {
    event: ModelEvent,
}

/// 한 provider를 쓰는 한 슬롯의 설정과 IO 부품이다. key와 URL은 여기 밖으로 나가지 않는다.
pub struct ModelSlot {
    pub brain_type: BotBrainType,
    pub client: Arc<dyn LlmProviderClient>,
    /// STANCE 모드에서 계획 질문 본문과 응답 해석에 쓰는 같은 jev client다.
    pub jev: Option<Arc<crate::bot::llm::jev_provider_client::JevProviderClient>>,
    pub stance: bool,
    pub model: String,
    pub health: Arc<LlmProviderHealth>,
    pub terminal_ticks: u32,
    /// frozen 설정이 정한 요청 간격이다. 한 슬롯이 이보다 자주 묻지 못한다.
    pub min_interval_ticks: u32,
}

/// 확정 요청의 수락·중복 검사와 provider 호출을 한곳에서 처리한다.
///
/// `admit`은 세션 잠금 안에서 InputBatch 수락과 원자적으로 실행되고, 같은 확정 tick에 수락/거부를 남긴다.
/// 외부 응답은 요청 thread가 `outcomes`에 넣고 `drain`이 아직 확정하지 않은 tick에 꺼낸다.
pub struct ModelGateway {
    slots: HashMap<usize, Arc<ModelSlot>>,
    http_client: Arc<dyn LlmHttpClient>,
    key_supplier: KeySupplier,
    executor: Arc<dyn LlmExecutor>,
    accepted: HashMap<RequestKey, Accepted>,
    resolved: HashMap<RequestKey, Settled>,
    admission: HashMap<usize, SlotAdmission>,
    outcomes: Arc<Mutex<Vec<Outcome>>>,
}

impl ModelGateway {
    pub fn new(
        slots: HashMap<usize, Arc<ModelSlot>>,
        http_client: Arc<dyn LlmHttpClient>,
        key_supplier: KeySupplier,
        executor: Arc<dyn LlmExecutor>,
    ) -> Self {
        Self {
            slots,
            http_client,
            key_supplier,
            executor,
            accepted: HashMap::new(),
            resolved: HashMap::new(),
            admission: HashMap::new(),
            outcomes: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn terminal_ticks(timeout_ms: i32) -> u32 {
        let ticks = (i64::from(timeout_ms.max(1)) + STEP_MILLIS - 1) / STEP_MILLIS;
        (ticks as u32).max(1) + TERMINAL_SLACK_TICKS
    }

    pub fn min_interval_ticks(interval_ms: i32) -> u32 {
        ((i64::from(interval_ms.max(0)) + STEP_MILLIS - 1) / STEP_MILLIS) as u32
    }

    pub fn has_slot(&self, slot: usize) -> bool {
        self.slots.contains_key(&slot)
    }

    /// 한 배치의 모델 요청을 수락하거나 거부한다. 신원이 같고 본문이 다르면 배치 전체를 거부한다.
    pub fn admit(
        &mut self,
        requests: &[ModelRequest],
        confirmed_tick: u32,
    ) -> Result<Vec<ModelEvent>, &'static str> {
        let staged = self.validate_admission(requests, confirmed_tick)?;
        self.admission = staged;
        let mut events = Vec::new();
        for request in requests {
            let key = RequestKey {
                slot: request.slot,
                generation: request.generation,
                sequence: request.sequence,
            };
            if !self.accepted.contains_key(&key) && !self.resolved.contains_key(&key) {
                events.push(self.dispatch(request, key, confirmed_tick));
            }
        }
        Ok(events)
    }

    fn validate_admission(
        &self,
        requests: &[ModelRequest],
        confirmed_tick: u32,
    ) -> Result<HashMap<usize, SlotAdmission>, &'static str> {
        if requests.len() > MAX_REQUESTS_PER_BATCH {
            return Err("too many model requests");
        }
        let mut seen = std::collections::HashSet::new();
        for request in requests {
            request.validate()?;
            let key = RequestKey {
                slot: request.slot,
                generation: request.generation,
                sequence: request.sequence,
            };
            if !seen.insert(key) {
                return Err("duplicate model request in one batch");
            }
            if request.observation_tick != confirmed_tick {
                return Err("model request observation tick does not match the batch");
            }
            if !self.slots.contains_key(&request.slot) {
                return Err("model request for a slot without a model bot");
            }
            // 같은 신원에 본문이나 관측이 다르면 거부하고, 모두 같은 재전송은 provider를 다시 부르지 않는다.
            if let Some(open) = self.accepted.get(&key) {
                if open.payload_hash != request.payload_hash
                    || open.digest != request.digest
                    || open.observation_tick != request.observation_tick
                {
                    return Err("conflicting model request");
                }
            }
            if let Some(settled) = self.resolved.get(&key) {
                if settled.payload_hash != request.payload_hash
                    || settled.digest != request.digest
                    || settled.observation_tick != request.observation_tick
                {
                    return Err("conflicting model request");
                }
            }
        }
        let mut staged = self.admission.clone();
        for request in requests {
            let key = RequestKey {
                slot: request.slot,
                generation: request.generation,
                sequence: request.sequence,
            };
            // 재접속 재전송은 이미 남긴 기록을 다시 쓰지 않고 provider도 다시 부르지 않는다.
            if self.accepted.contains_key(&key) || self.resolved.contains_key(&key) {
                continue;
            }
            let interval = self.slots[&request.slot].min_interval_ticks;
            Self::allow(
                staged.entry(request.slot).or_default(),
                request,
                key,
                interval,
            )?;
        }
        Ok(staged)
    }

    pub fn validate_requests(
        &self,
        requests: &[ModelRequest],
        tick: u32,
    ) -> Result<(), &'static str> {
        self.validate_admission(requests, tick).map(|_| ())
    }

    pub fn frozen_models(&self) -> Vec<(usize, String)> {
        let mut values: Vec<_> = self
            .slots
            .iter()
            .map(|(slot, value)| (*slot, value.model.clone()))
            .collect();
        values.sort_by_key(|(slot, _)| *slot);
        values
    }

    /// 기록된 수락과 종단 이벤트로 순서를 복원한다. 재시작 전 외부 요청은 다시 실행하지 않는다.
    pub fn restore_events(&mut self, events: &[ModelEvent], tick: u32) -> Vec<ModelEvent> {
        for event in events {
            let key = RequestKey {
                slot: event.slot,
                generation: event.generation,
                sequence: event.sequence,
            };
            let admission = self.admission.entry(event.slot).or_default();
            if event.generation > admission.generation {
                *admission = SlotAdmission {
                    generation: event.generation,
                    ..SlotAdmission::default()
                };
            }
            if event.generation == admission.generation {
                admission.next_sequence = admission.next_sequence.max(event.sequence + 1);
                admission.last_request_tick = Some(event.observation_tick);
            }
            if event.kind == ACCEPTED {
                admission.outstanding = Some(key);
                self.accepted.insert(
                    key,
                    Accepted {
                        observation_tick: event.observation_tick,
                        terminal_tick: event.terminal_tick,
                        digest: event.digest.clone().unwrap_or_default(),
                        payload_hash: event.payload_hash.clone().unwrap_or_default(),
                    },
                );
            } else if matches!(
                event.kind.as_str(),
                REJECTED | COMPLETED | FAILED | BACKED_OFF
            ) {
                let open = self.accepted.remove(&key);
                self.settle(
                    key,
                    event.observation_tick,
                    event.digest.as_deref().unwrap_or_else(|| {
                        open.as_ref().map(|v| v.digest.as_str()).unwrap_or_default()
                    }),
                    event.payload_hash.as_deref().unwrap_or_else(|| {
                        open.as_ref()
                            .map(|v| v.payload_hash.as_str())
                            .unwrap_or_default()
                    }),
                );
            }
        }
        let mut open: Vec<_> = self.accepted.drain().collect();
        open.sort_by_key(|(key, _)| (key.slot, key.generation, key.sequence));
        let mut failures = Vec::new();
        for (key, value) in open {
            self.settle(
                key,
                value.observation_tick,
                &value.digest,
                &value.payload_hash,
            );
            failures.push(ModelEvent {
                kind: FAILED.into(),
                slot: key.slot,
                generation: key.generation,
                sequence: key.sequence,
                observation_tick: value.observation_tick,
                digest: None,
                payload_hash: None,
                terminal_tick: 0,
                resume_tick: 0,
                play_key: None,
                aim_key: None,
                reason: Some("serverRestart".into()),
            });
        }
        let _ = tick;
        failures
    }

    /// 한 슬롯이 띄울 수 있는 요청 수와 간격, generation·sequence 순서를 지킨다.
    /// generation은 신뢰된 abandon 호출만 교체한다. 요청 자체로 제한을 초기화할 수 없다.
    fn allow(
        state: &mut SlotAdmission,
        request: &ModelRequest,
        key: RequestKey,
        interval: u32,
    ) -> Result<(), &'static str> {
        if request.generation < state.generation {
            return Err("model request from a replaced bot generation");
        }
        if request.generation > state.generation {
            return Err("model request from an unregistered bot generation");
        }
        if request.sequence != state.next_sequence {
            return Err("unexpected model request sequence");
        }
        if state.outstanding.is_some() {
            return Err("a model request is already outstanding for this bot");
        }
        if let Some(last) = state.last_request_tick {
            // 설정 간격이 0이어도 같은 관측 tick을 여러 요청으로 소비하지 않는다.
            if request.observation_tick < last.saturating_add(interval.max(1)) {
                return Err("model requests are paced by the frozen interval");
            }
        }
        state.next_sequence = request
            .sequence
            .checked_add(1)
            .ok_or("model request sequence exhausted")?;
        state.outstanding = Some(key);
        state.last_request_tick = Some(request.observation_tick);
        Ok(())
    }

    /// 요청이 끝났다. 그 슬롯은 다시 물을 수 있다.
    fn settle(&mut self, key: RequestKey, observation_tick: u32, digest: &str, payload_hash: &str) {
        self.resolved.insert(
            key,
            Settled {
                observation_tick,
                payload_hash: payload_hash.to_string(),
                digest: digest.to_string(),
            },
        );
        if let Some(state) = self.admission.get_mut(&key.slot) {
            if state.outstanding == Some(key) {
                state.outstanding = None;
            }
        }
    }

    fn reject(
        &mut self,
        request: &ModelRequest,
        key: RequestKey,
        reason: &str,
        resume_tick: u32,
    ) -> ModelEvent {
        let event = ModelEvent {
            kind: REJECTED.to_string(),
            slot: request.slot,
            generation: request.generation,
            sequence: request.sequence,
            observation_tick: request.observation_tick,
            digest: Some(request.digest.clone()),
            payload_hash: Some(request.payload_hash.clone()),
            terminal_tick: 0,
            resume_tick,
            play_key: None,
            aim_key: None,
            reason: Some(reason.chars().take(MAX_REASON_LENGTH).collect()),
        };
        self.settle(
            key,
            request.observation_tick,
            &request.digest,
            &request.payload_hash,
        );
        event
    }

    fn dispatch(
        &mut self,
        request: &ModelRequest,
        key: RequestKey,
        confirmed_tick: u32,
    ) -> ModelEvent {
        let Some(slot) = self.slots.get(&request.slot).cloned() else {
            return self.reject(request, key, "no model bot in this slot", 0);
        };
        let stance_payload = request.payload.policy == STANCE_POLICY;
        if stance_payload != slot.stance {
            return self.reject(
                request,
                key,
                "model request policy does not match the session",
                0,
            );
        }
        // deadline이 세션 tick 한계를 넘으면 C# 검증기가 거부하므로 묻지 않는다.
        let terminal_tick = request.observation_tick.saturating_add(slot.terminal_ticks);
        if terminal_tick >= MAX_TICKS {
            return self.reject(request, key, "session is too close to its tick limit", 0);
        }
        // 원본의 즉시 backoff 분기는 다음 확정 프레임의 거부 응답으로 옮겨진다.
        // 남은 back-off 기간을 확정 tick으로 옮겨, 그때까지 클라이언트가 규칙 brain으로 계속 행동한다.
        if slot.health.is_backing_off() {
            let resume = resume_tick(confirmed_tick, slot.health.backoff_remaining_millis());
            return self.reject(request, key, "provider is backing off", resume);
        }
        let candidates = to_candidates(&request.payload);
        let written = if slot.stance {
            match &slot.jev {
                Some(jev) => {
                    jev.stance_body(&candidates.criteria(), candidates.state(), &slot.model)
                }
                None => Err(LlmCallFailure::new("stance body unavailable")),
            }
        } else {
            slot.client.request_body(&candidates, &slot.model)
        };
        let body = match written {
            Ok(body) => body,
            Err(failure) => {
                slot.health.record_failure(&failure);
                let message = failure.message().to_string();
                return self.reject(request, key, &message, 0);
            }
        };
        let outcomes = self.outcomes.clone();
        let http_client = self.http_client.clone();
        let identity = (
            request.slot,
            request.generation,
            request.sequence,
            request.observation_tick,
        );
        let health = slot.health.clone();
        let allowed: Vec<String> = allowed_keys(&request.payload);
        let job_slot = slot.clone();
        // 키는 원본처럼 요청 job 안에서 읽는다. DB·cache miss IO가 세션 잠금을 막지 않는다.
        let key_supplier = self.key_supplier.clone();
        let submitted = self.executor.execute(Box::new(move || {
            let outcome = call(
                job_slot.as_ref(),
                http_client.as_ref(),
                &key_supplier,
                &body,
                &allowed,
                &health,
                identity,
            );
            if let Ok(mut queue) = outcomes.lock() {
                queue.push(outcome);
            }
        }));
        if submitted.is_err() {
            // 원본의 executor-full 즉시 fallback은 이 거부 응답 시점으로 옮겨진다.
            return self.reject(request, key, "request pool full", 0);
        }
        self.accepted.insert(
            key,
            Accepted {
                observation_tick: request.observation_tick,
                terminal_tick,
                payload_hash: request.payload_hash.clone(),
                digest: request.digest.clone(),
            },
        );
        ModelEvent {
            kind: ACCEPTED.to_string(),
            slot: request.slot,
            generation: request.generation,
            sequence: request.sequence,
            observation_tick: request.observation_tick,
            digest: Some(request.digest.clone()),
            payload_hash: Some(request.payload_hash.clone()),
            terminal_tick,
            resume_tick: 0,
            play_key: None,
            aim_key: None,
            reason: None,
        }
    }

    /// 아직 확정하지 않은 tick에 실을 외부 결과다. deadline을 넘긴 요청은 timeout으로 끝낸다.
    ///
    /// 먼저 도착한 결과를 적용하고 남은 것만 timeout 처리하므로, deadline tick에서 둘이 겹치면 결과가 이긴다.
    pub fn drain(&mut self, confirmed_tick: u32) -> Vec<ModelEvent> {
        let mut arrived = Vec::new();
        if let Ok(mut queue) = self.outcomes.lock() {
            arrived.append(&mut queue);
        }
        let mut events = Vec::new();
        for outcome in arrived {
            let key = RequestKey {
                slot: outcome.event.slot,
                generation: outcome.event.generation,
                sequence: outcome.event.sequence,
            };
            // 이미 끝난 요청의 늦은 결과는 버린다. 교체된 generation도 여기서 걸린다.
            let Some(open) = self.accepted.remove(&key) else {
                continue;
            };
            self.settle(key, open.observation_tick, &open.digest, &open.payload_hash);
            let mut event = outcome.event;
            if event.kind == BACKED_OFF {
                // 남은 back-off 기간을 이 결과가 실리는 확정 tick 기준으로 옮긴다.
                let remaining = self
                    .slots
                    .get(&key.slot)
                    .map(|slot| slot.health.backoff_remaining_millis())
                    .unwrap_or(0);
                event.resume_tick = resume_tick(confirmed_tick, remaining);
            }
            events.push(event);
        }
        let overdue: Vec<RequestKey> = self
            .accepted
            .iter()
            .filter(|(_, open)| open.terminal_tick <= confirmed_tick + 1)
            .map(|(key, _)| *key)
            .collect();
        for key in overdue {
            if let Some(open) = self.accepted.remove(&key) {
                self.settle(key, open.observation_tick, &open.digest, &open.payload_hash);
                events.push(ModelEvent {
                    kind: FAILED.to_string(),
                    slot: key.slot,
                    generation: key.generation,
                    sequence: key.sequence,
                    observation_tick: open.observation_tick,
                    digest: None,
                    payload_hash: None,
                    terminal_tick: 0,
                    resume_tick: 0,
                    play_key: None,
                    aim_key: None,
                    reason: Some("provider timed out".to_string()),
                });
            }
        }
        events.truncate(MAX_EVENTS_PER_FRAME);
        events
    }

    /// 같은 슬롯의 봇이 교체되면 이전 generation의 대기 요청은 결과를 적용하지 않는다.
    pub fn abandon(&mut self, slot: usize, generation: i64) {
        let stale: Vec<RequestKey> = self
            .accepted
            .keys()
            .filter(|key| key.slot == slot && key.generation < generation)
            .copied()
            .collect();
        for key in stale {
            if let Some(open) = self.accepted.remove(&key) {
                self.settle(key, open.observation_tick, &open.digest, &open.payload_hash);
            }
        }
        let state = self.admission.entry(slot).or_default();
        if generation > state.generation {
            state.generation = generation;
            state.next_sequence = 0;
            state.outstanding = None;
        }
    }
}

fn allowed_keys(payload: &ModelRequestPayload) -> Vec<String> {
    payload
        .criteria
        .iter()
        .map(|option| option.key.clone())
        .collect()
}

/// 확정 tick 기준의 재개 시점이다. 남은 기간이 없으면 다음 tick부터 다시 묻는다.
fn resume_tick(confirmed_tick: u32, remaining_millis: i64) -> u32 {
    let ticks = (remaining_millis.max(0) + STEP_MILLIS - 1) / STEP_MILLIS;
    confirmed_tick
        .saturating_add(1)
        .saturating_add(ticks as u32)
        .min(MAX_TICKS - 1)
}

/// 요청 pool에서 실행된다. 키도 여기서 읽고 선택지 밖의 답은 unknown selection으로 끝낸다.
///
/// job이 panic해도 원본처럼 thread를 잃지 않고, 이 함수가 잡아 실패 결과를 남긴다.
fn call(
    slot: &ModelSlot,
    http_client: &dyn LlmHttpClient,
    key_supplier: &KeySupplier,
    body: &str,
    allowed: &[String],
    health: &LlmProviderHealth,
    identity: (usize, i64, i64, u32),
) -> Outcome {
    let attempted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let api_key = key_supplier()?;
        let supplied_key = api_key.clone();
        let supplied: KeySupplier = Arc::new(move || Ok(supplied_key.clone()));
        let redact = |text: &str| {
            if api_key.is_empty() {
                text.to_string()
            } else {
                text.replace(&api_key, "[redacted]")
            }
        };
        // provider가 키를 응답에 되돌려도 health 기록과 확정 이벤트에 노출하지 않는다.
        post(
            slot.client.as_ref(),
            http_client,
            &supplied,
            body,
            |response| match (slot.stance, &slot.jev) {
                (true, Some(jev)) => jev.parse_stance(response),
                _ => slot.client.parse_response(response),
            },
        )
        .map(|mut answer| {
            answer.reason = answer.reason.map(|reason| redact(&reason));
            answer.aim_key = answer
                .aim_key
                .filter(|key| valid_key(key) && (api_key.is_empty() || !key.contains(&api_key)));
            answer
        })
        .map_err(|failure| {
            LlmCallFailure::with_provider_message(
                redact(failure.message()),
                failure.status(),
                failure.retry_after_millis(),
                failure.provider_message().map(redact),
            )
        })
    }));
    let parsed: Result<LlmAnswer, LlmCallFailure> = match attempted {
        Ok(parsed) => parsed,
        Err(_) => Err(LlmCallFailure::new(format!(
            "{} request failed: RuntimeException",
            slot.client.r#type()
        ))),
    };
    let (slot_index, generation, sequence, observation_tick) = identity;
    let outcome = |kind: &str,
                   play: Option<String>,
                   aim: Option<String>,
                   reason: Option<String>| ModelEvent {
        kind: kind.to_string(),
        slot: slot_index,
        generation,
        sequence,
        observation_tick,
        digest: None,
        payload_hash: None,
        terminal_tick: 0,
        resume_tick: 0,
        play_key: play,
        aim_key: aim,
        reason: reason.map(|text| text.chars().take(MAX_REASON_LENGTH).collect()),
    };
    match parsed {
        Ok(answer) => {
            health.record_success();
            let Some(play_key) = answer
                .play_key
                .filter(|key| allowed.iter().any(|k| k == key))
            else {
                return Outcome {
                    event: outcome(FAILED, None, None, Some("unknown selection".to_string())),
                };
            };
            let aim_key = answer.aim_key.filter(|_| !slot.stance);
            Outcome {
                event: outcome(COMPLETED, Some(play_key), aim_key, answer.reason),
            }
        }
        Err(failure) => {
            health.record_failure(&failure);
            let message = failure.message().to_string();
            // backoff 여부를 남기고, 남은 기간은 결과를 확정할 때 다시 읽는다.
            let remaining = health.backoff_remaining_millis();
            if remaining > 0 {
                return Outcome {
                    event: outcome(BACKED_OFF, None, None, Some(message)),
                };
            }
            Outcome {
                event: outcome(FAILED, None, None, Some(message)),
            }
        }
    }
}

/// frozen persona와 서버 설정으로 한 슬롯의 모델 정책을 정한다. 키를 읽을 수 없으면 규칙 brain으로 돌린다.
pub fn policy_snapshot(
    slot: usize,
    brain_type: BotBrainType,
    properties: &LlmBotProperties,
    has_key: bool,
) -> ModelPolicySnapshot {
    let jev = brain_type == BotBrainType::Jev;
    let mode = if !jev {
        "PLAY".to_string()
    } else if properties.jev_card() {
        JEV_MODE_CARD.to_string()
    } else if properties.jev_stance() {
        JEV_MODE_STANCE.to_string()
    } else {
        "PLAY".to_string()
    };
    let interval = if jev {
        properties.jev_min_interval_ms
    } else {
        properties.min_interval_ms
    };
    ModelPolicySnapshot {
        slot,
        brain_type: match brain_type {
            BotBrainType::Jev => "JEV",
            BotBrainType::Openrouter => "OPENROUTER",
            BotBrainType::Rule => "RULE",
        }
        .to_string(),
        mode,
        min_interval_ticks: ModelGateway::min_interval_ticks(interval),
        terminal_ticks: ModelGateway::terminal_ticks(properties.timeout_ms),
        fallback_to_rule: !has_key || !properties.has_key_secret(),
    }
}

pub fn http_timeout(properties: &LlmBotProperties) -> Duration {
    Duration::from_millis(properties.timeout_ms.max(1) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(key: &str, text: &str) -> ModelOption {
        ModelOption {
            key: key.to_string(),
            text: text.to_string(),
        }
    }

    pub(crate) fn payload(policy: &str) -> ModelRequestPayload {
        ModelRequestPayload {
            policy: policy.to_string(),
            criteria: vec![
                option("p0", "fire_shot (damage spell, cost 3) hits 1 enemy unit"),
                option(WAIT, "Cast nothing now and keep the mana"),
            ],
            state: vec![
                ModelStateEntry {
                    key: "mana".to_string(),
                    json: "5".to_string(),
                },
                ModelStateEntry {
                    key: "enemyNearOurBase".to_string(),
                    json: "true".to_string(),
                },
            ],
            aims: vec![],
        }
    }

    pub(crate) fn request(tick: u32) -> ModelRequest {
        let payload = payload(CAST_POLICY);
        ModelRequest {
            slot: 0,
            generation: 0,
            sequence: 0,
            observation_tick: tick,
            digest: "a".repeat(64),
            payload_hash: payload_hash(&payload),
            payload,
        }
    }

    #[test]
    fn the_canonical_payload_framing_is_language_independent() {
        let payload = payload(CAST_POLICY);
        let bytes = canonical_payload(&payload);
        // 머리말 문자열의 길이가 4바이트 big endian으로 먼저 온다.
        assert_eq!(&bytes[..4], &25_u32.to_be_bytes());
        assert_eq!(&bytes[4..29], b"lockstep-model-payload-v2");
        assert_eq!(payload_hash(&payload).len(), 64);
        let mut other = payload.clone();
        other.criteria[0].text.push('!');
        assert_ne!(payload_hash(&other), payload_hash(&payload));
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// 두 언어가 같은 바이트와 hash를 내는지 확인하는 벡터다.
    /// 한국어·이모지·줄바꿈·따옴표와 double로 담을 수 없는 정수를 포함한다.
    /// submodule 단독 clone에서도 돌도록 루트 .plan 파일을 읽지 않고 여기에 보존한다.
    #[test]
    fn the_shared_wire_vectors_hash_the_same_in_both_languages() {
        let unicode = ModelRequestPayload {
            policy: CAST_POLICY.to_string(),
            criteria: vec![
                option("fire_shot", "불꽃 한 발 🚀"),
                option(WAIT, "Wait\nfor mana"),
            ],
            state: vec![
                ModelStateEntry {
                    key: "turn".to_string(),
                    json: "1.0".to_string(),
                },
                ModelStateEntry {
                    key: "label".to_string(),
                    json: "\"우리 기지 🚀\"".to_string(),
                },
            ],
            aims: vec![],
        };
        assert_eq!(
            hex(&canonical_payload(&unicode)),
            "000000196c6f636b737465702d6d6f64656c2d7061796c6f61642d763200000004636173740000000200000009\
             666972655f73686f7400000013ebb688eabd8320ed959c20ebb09c20f09f9a8000000004776169740000000d57\
             6169740a666f72206d616e6100000002000000047475726e00000003312e30000000056c6162656c0000001422\
             ec9ab0eba6ac20eab8b0eca78020f09f9a802200000000"
                .replace(['\n', ' '], "")
        );
        assert_eq!(
            payload_hash(&unicode),
            "a643e710bb3e8fc118138240a92865a11bae7a41cb45978e403897ca9df5e4cc"
        );

        let wide = ModelRequestPayload {
            policy: CAST_POLICY.to_string(),
            criteria: vec![option("p0", "A \"quoted\" / summon")],
            state: vec![ModelStateEntry {
                key: "hand".to_string(),
                json: "[{\"id\":9007199254740993,\"cost\":3}]".to_string(),
            }],
            aims: vec![ModelAimGroup {
                play_key: "p0".to_string(),
                aims: vec![option("near_high", "위"), option("near_low", "아래")],
            }],
        };
        assert_eq!(
            hex(&canonical_payload(&wide)),
            "000000196c6f636b737465702d6d6f64656c2d7061796c6f61642d76320000000463617374000000010000000270\
             300000001341202271756f74656422202f2073756d6d6f6e000000010000000468616e64000000225b7b22696422\
             3a393030373139393235343734303939332c22636f7374223a337d5d0000000100000002703000000002000000096\
             e6561725f6869676800000003ec9c84000000086e6561725f6c6f7700000006ec9584eb9e98"
                .replace(['\n', ' '], "")
        );
        assert_eq!(
            payload_hash(&wide),
            "7a082043e1de0fee0a09ddba4648d583a467e871f3c7d45def65019365fd0033"
        );
    }

    #[test]
    fn the_resume_tick_follows_the_remaining_backoff_from_the_confirmed_tick() {
        // 30초 back-off는 600 tick이다.
        assert_eq!(resume_tick(100, 30_000), 701);
        // 남은 기간이 없으면 다음 tick부터 다시 묻는다.
        assert_eq!(resume_tick(100, 0), 101);
        assert_eq!(resume_tick(100, -5), 101);
        // tick 한계를 넘지 않는다.
        assert!(resume_tick(11_000, 30_000) < MAX_TICKS);
    }

    #[test]
    fn a_payload_that_does_not_match_its_hash_is_refused() {
        let mut request = request(1);
        assert_eq!(request.validate(), Ok(()));
        request.payload.criteria[0].text.push('!');
        assert_eq!(
            request.validate(),
            Err("model request payload does not match its hash")
        );
    }

    #[test]
    fn payload_bounds_are_checked() {
        let mut long = payload(CAST_POLICY);
        long.criteria[0].text = "x".repeat(MAX_OPTION_TEXT_LENGTH + 1);
        assert_eq!(validate_payload(&long), Err("invalid model request option"));
        let mut unknown = payload(CAST_POLICY);
        unknown.policy = "other".to_string();
        assert_eq!(
            validate_payload(&unknown),
            Err("unknown model request policy")
        );
        let mut duplicate = payload(CAST_POLICY);
        duplicate.criteria.push(option("p0", "again"));
        assert_eq!(
            validate_payload(&duplicate),
            Err("invalid model request option")
        );
        let mut orphan = payload(CAST_POLICY);
        orphan.aims.push(ModelAimGroup {
            play_key: "p9".to_string(),
            aims: vec![option("block", "a"), option("ally", "b")],
        });
        assert_eq!(validate_payload(&orphan), Err("invalid model aim group"));
    }

    #[test]
    fn the_candidates_keep_the_observed_options_and_state() {
        let mut payload = payload(CAST_POLICY);
        payload.aims.push(ModelAimGroup {
            play_key: "p0".to_string(),
            aims: vec![
                option("block", "between the base"),
                option("ally", "next to"),
            ],
        });
        let candidates = to_candidates(&payload);
        assert_eq!(candidates.plays().len(), 1);
        assert_eq!(
            candidates.describe(Some("p0")),
            Some("fire_shot (damage spell, cost 3) hits 1 enemy unit")
        );
        assert_eq!(
            candidates.wait_description(),
            Some("Cast nothing now and keep the mana")
        );
        assert!(candidates.asks_aims());
        // state는 넣은 순서와 JSON 타입을 그대로 쓴다.
        assert_eq!(
            serde_json::to_string(candidates.state()).ok().as_deref(),
            Some(r#"{"mana":5,"enemyNearOurBase":true}"#)
        );
    }

    #[test]
    fn the_terminal_tick_follows_the_http_timeout() {
        assert_eq!(ModelGateway::terminal_ticks(4_000), 82);
        assert_eq!(ModelGateway::terminal_ticks(50), 3);
        assert_eq!(ModelGateway::terminal_ticks(0), 3);
        assert_eq!(ModelGateway::min_interval_ticks(1_500), 30);
        assert_eq!(ModelGateway::min_interval_ticks(500), 10);
        assert_eq!(ModelGateway::min_interval_ticks(0), 0);
    }

    #[test]
    fn the_policy_snapshot_carries_no_key_or_url() {
        let properties = LlmBotProperties::defaults();
        let jev = policy_snapshot(1, BotBrainType::Jev, &properties, true);
        assert_eq!(jev.mode, JEV_MODE_STANCE);
        assert_eq!(jev.min_interval_ticks, 10);
        assert_eq!(jev.terminal_ticks, 82);
        // 기본 설정에는 key secret이 없으므로 규칙 brain으로 돌린다.
        assert!(jev.fallback_to_rule);
        let open_router = policy_snapshot(0, BotBrainType::Openrouter, &properties, true);
        assert_eq!(open_router.mode, "PLAY");
        assert_eq!(open_router.min_interval_ticks, 30);
        let json = serde_json::to_string(&jev).unwrap();
        assert!(!json.contains("key"), "{json}");
        assert!(!json.contains("http"), "{json}");
    }
}
