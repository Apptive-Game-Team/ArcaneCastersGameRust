use std::sync::Arc;
use std::time::Instant;

use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::dto::sync::sync_info_dto::SyncInfoDto;
use ac_sim::game::service::game_loop::{GameLoop, GameLoopBody};
use ac_sim::game::service::system::game_object_add_remote_system::GameObjectAddRemoteSystem;
use ac_sim::game::service::system::game_system::GameSystem;

use super::start_gate::StartGate;
use super::util::game_loop_factory::SessionLoop;

/// 준비 중에도 watchdog 생존 tick을 유지하며 전투 update는 호출하지 않는다.
pub struct StartLoop {
    body: Box<dyn SessionLoop>,
    gate: Arc<StartGate>,
    session: Arc<SessionObject>,
    started: bool,
    statistics: Arc<crate::statistic::service::statistic_service::StatisticRecorder>,
}

impl StartLoop {
    pub fn new(
        body: Box<dyn SessionLoop>,
        gate: Arc<StartGate>,
        session: Arc<SessionObject>,
        statistics: Arc<crate::statistic::service::statistic_service::StatisticRecorder>,
    ) -> Self {
        let context = body.game_loop().get_game_context();
        context.get_game_timer().restart_countdown();
        context.get_game_timer().set_paused(true);
        // 생성 버퍼만 반영한다. component update, physics와 bot은 실행하지 않는다.
        GameObjectAddRemoteSystem.update(context);
        Self {
            body,
            gate,
            session,
            started: false,
            statistics,
        }
    }

    fn snapshot(&self, user: i64) -> serde_json::Value {
        let base = self.body.game_loop();
        base.build_snapshot();
        let context = base.get_game_context();
        let data = context.get_game_session_data();
        let (left_mana, left_hp) = {
            let left = data.left_player_data.borrow();
            (left.mana, left.hp)
        };
        let (right_mana, right_hp) = {
            let right = data.right_player_data.borrow();
            (right.mana, right.hp)
        };
        let sync = SyncInfoDto {
            r#type: "sync".to_string(),
            remaining_time: context.get_game_timer().get_remaining_time_seconds() as i32,
            practice_paused: self.started && context.get_game_timer().is_paused(),
            updated_mana: if user == self.session.get_left_user_id() {
                left_mana
            } else {
                right_mana
            },
            left_player_hp: left_hp,
            right_player_hp: right_hp,
            snapshot_response_dto: base.get_last_snapshot(user),
            projectile_dtos: Vec::new(),
            events: Vec::new(),
            tick_rate: context.get_tick_rate(),
        };
        serde_json::to_value(sync)
            .unwrap_or_else(|error| panic!("초기 snapshot 직렬화 실패: {error}"))
    }
}

impl GameLoopBody for StartLoop {
    fn game_loop(&self) -> &GameLoop {
        self.body.game_loop()
    }
    fn game_loop_mut(&mut self) -> &mut GameLoop {
        self.body.game_loop_mut()
    }

    fn update(&mut self) {
        if !self.started {
            // gate의 running 공개 직후 scheduler가 과거 ping deadline을 읽지 않게 한다.
            self.session.ping(self.session.get_left_user_id());
            self.session.ping(self.session.get_right_user_id());
        }
        let running = self.gate.tick(Instant::now(), |user| self.snapshot(user));
        if self.gate.cancellation().is_some() {
            self.body.game_loop().close();
            return;
        }
        if !running {
            return;
        }
        if !self.started {
            self.statistics.begin_play();
            let context = self.body.game_loop().get_game_context();
            context.get_game_timer().restart_countdown();
            self.session.ping(self.session.get_left_user_id());
            self.session.ping(self.session.get_right_user_id());
            self.started = true;
            tracing::info!(
                "[SessionStart] 경기 시작; sessionId: {}",
                self.session.get_session_id()
            );
        }
        self.body.update();
    }

    fn handle_game_end(&mut self) {
        if self.started {
            self.body.handle_game_end();
        } else {
            self.gate.fail();
            self.body.game_loop().close();
        }
    }
}
