use super::{
    custom_battle_request::CustomBattleRequest, local_database::LocalDatabase,
    local_token_jwt_decoder::LocalTokenJwtDecoder, policy_observation,
};
use crate::session::service::session_service::SessionService;
use ac_protocol::{common::SessionType, session::dto::session_dto::SessionDto};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Battle {
    id: String,
    bot: i64,
    expires: Instant,
    observation: Option<Value>,
}
pub struct CustomBattleService {
    pub hash: String,
    pub sessions: Arc<SessionService>,
    database: Arc<LocalDatabase>,
    decoder: Arc<LocalTokenJwtDecoder>,
    battle: Mutex<Option<Battle>>,
}
impl CustomBattleService {
    pub fn new(
        hash: String,
        sessions: Arc<SessionService>,
        database: Arc<LocalDatabase>,
        decoder: Arc<LocalTokenJwtDecoder>,
    ) -> Self {
        Self {
            hash,
            sessions,
            database,
            decoder,
            battle: Mutex::new(None),
        }
    }
    pub fn create(&self, r: CustomBattleRequest) -> Result<Value, String> {
        r.validate(&self.database, &self.hash)?;
        let mut slot = self.battle.lock().map_err(|_| "battle lock failed")?;
        if let Some(b) = slot.as_ref() {
            if self.sessions.get_session_object(&b.id).is_some() {
                return Err("battle already active".into());
            }
        }
        if !self.sessions.get_session_entries().is_empty() {
            return Err("local server already has a session".into());
        }
        for (id, deck) in [(r.human_id, &r.human_deck), (r.bot_id, &r.bot_deck)] {
            self.database
                .write_player(id, 1., deck, deck)
                .map_err(|_| "cannot prepare local participant")?;
        }
        let dto = SessionDto::new(
            Some(r.session_id.clone()),
            Some(r.human_id),
            Some(r.bot_id),
            Some(SessionType::Pvp),
            None,
            Some(r.human_deck),
            Some(r.bot_deck),
            Some(20),
        )
        .map_err(|e| e.to_string())?;
        self.decoder.set_member_id(r.human_id);
        let created = self
            .sessions
            .create_session_for_attempt(Some(&r.session_id), &dto)
            .map_err(|e| e.to_string())?;
        if !created.ready {
            if let Some(entry) = self.sessions.get_session_entry(&r.session_id) {
                entry.handle.close();
                entry.handle.interrupt_loop_thread();
            }
            return Err("custom loop did not become ready".into());
        }
        *slot = Some(Battle {
            id: r.session_id.clone(),
            bot: r.bot_id,
            expires: Instant::now() + Duration::from_secs(600),
            observation: None,
        });
        let map = self
            .sessions
            .get_session_object(&r.session_id)
            .ok_or("session missing")?
            .get_map()
            .name();
        if !matches!(map, "GRASSLAND" | "RIVER") {
            if let Some(entry) = self.sessions.get_session_entry(&r.session_id) {
                entry.handle.close();
                entry.handle.interrupt_loop_thread();
            }
            *slot = None;
            return Err("map is not supported by this policy".into());
        }
        Ok(json!({"sessionId":r.session_id,"humanId":r.human_id,"botId":r.bot_id,"mapType":map}))
    }
    pub fn observe(&self, id: &str) -> Result<Value, String> {
        let mut slot = self.battle.lock().map_err(|_| "battle lock failed")?;
        let b = slot
            .as_mut()
            .filter(|b| b.id == id)
            .ok_or("unknown custom session")?;
        let session = self
            .sessions
            .get_session_object(id)
            .ok_or("custom session ended")?;
        if Instant::now() >= b.expires {
            return Err("custom session expired".into());
        }
        session.ping(b.bot);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let bot = b.bot;
        if !session.submit_action("customPolicyObservation", move |ctx| {
            let _ = tx.send(policy_observation::observe(ctx, bot));
        }) {
            return Err("session loop unavailable".into());
        }
        let result = rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "observation timeout")??;
        b.observation = Some(result.clone());
        Ok(result)
    }
    pub fn action(&self, id: &str, frame: i32, action: usize) -> Result<Value, String> {
        let mut slot = self.battle.lock().map_err(|_| "battle lock failed")?;
        let b = slot
            .as_mut()
            .filter(|b| b.id == id)
            .ok_or("unknown custom session")?;
        if Instant::now() >= b.expires {
            return Err("custom session expired".into());
        }
        let observation = b
            .observation
            .take()
            .ok_or("observation required before action")?;
        if observation["frame"].as_i64() != Some(i64::from(frame))
            || observation["mask"].get(action).and_then(Value::as_bool) != Some(true)
        {
            return Err("invalid frame or masked action".into());
        }
        if action == 0 {
            return Ok(json!({"wait":true}));
        }
        let c = &observation["candidates"][action - 1];
        let request = ac_sim::game::dto::input::magic_use_request_dto::MagicUseRequestDto {
            r#type: Some("useMagic".into()),
            magic_id: c["magic_id"].as_i64().ok_or("invalid candidate")?,
            id: frame,
            position: Some(ac_sim::game::domain::object::vector3::Vector3::new(
                c["x"].as_f64().ok_or("invalid x")? as f32,
                0.,
                c["z"].as_f64().ok_or("invalid z")? as f32,
            )),
        };
        let session = self
            .sessions
            .get_session_object(id)
            .ok_or("custom session ended")?;
        let bot = b.bot;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        if !session.submit_action("customPolicyInput", move |ctx| {
            let result = if ctx.get_frame_num() - frame > 10 {
                Err("stale policy action".to_string())
            } else {
                ctx.get_magic_input_handler()
                    .ok_or("input handler missing".to_string())
                    .and_then(|h| {
                        serde_json::to_value(h.handle_input(ctx, bot, &request))
                            .map_err(|e| e.to_string())
                    })
            };
            let _ = tx.send(result);
        }) {
            return Err("session loop unavailable".into());
        }
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| "action timeout")?
    }
    pub fn close(&self, id: &str) -> Result<(), String> {
        let mut slot = self.battle.lock().map_err(|_| "battle lock failed")?;
        let b = slot
            .as_ref()
            .filter(|b| b.id == id)
            .ok_or("unknown custom session")?;
        if let Some(entry) = self.sessions.get_session_entry(&b.id) {
            entry.handle.close();
            entry.handle.interrupt_loop_thread();
        }
        *slot = None;
        Ok(())
    }
    pub fn expire(&self) {
        let id = self.battle.lock().ok().and_then(|b| {
            b.as_ref()
                .filter(|b| Instant::now() >= b.expires)
                .map(|b| b.id.clone())
        });
        if let Some(id) = id {
            let _ = self.close(&id);
        }
    }
}
