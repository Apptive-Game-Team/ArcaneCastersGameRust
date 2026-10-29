//! 공통 시뮬레이션으로 검증한 결과와 보상을 같은 transaction에 저장한다.

use std::time::Duration;

use ac_data::auth::user_repository;
use ac_data::error::{DataError, DataResult};
use ac_data::game::lockstep_result_repository::{self, CompletedResult};
use ac_data::game::mmr_service::{self, ResultMmr, ResultType};
use ac_data::game::user_scenario_repository;
use ac_data::statistic::game_result::SessionType;
use ac_data::statistic::statistic_repository;
use serde_json::{Value, json};

use crate::lockstep::SessionStart;
use crate::lockstep_verifier::{VerifiedBattle, VerifiedLoser};

pub async fn persist(
    pool: &ac_data::PgPool,
    start: &SessionStart,
    verified: &VerifiedBattle,
    elapsed: Duration,
    server_version: &str,
) -> DataResult<Value> {
    persist_inner(pool, start, verified, elapsed, server_version, None).await
}

pub async fn persist_owned(
    pool: &ac_data::PgPool,
    start: &SessionStart,
    verified: &VerifiedBattle,
    elapsed: Duration,
    server_version: &str,
    owner: &str,
    token: &str,
) -> DataResult<Value> {
    persist_inner(
        pool,
        start,
        verified,
        elapsed,
        server_version,
        Some((owner, token)),
    )
    .await
}

async fn persist_inner(
    pool: &ac_data::PgPool,
    start: &SessionStart,
    verified: &VerifiedBattle,
    elapsed: Duration,
    server_version: &str,
    lease: Option<(&str, &str)>,
) -> DataResult<Value> {
    let statistics = verified
        .statistics(start, elapsed)
        .map_err(|_| DataError::InvalidArgument("Invalid verified battle".into()))?;
    let initial: Value = serde_json::from_str(&start.initial_state_json)
        .map_err(|_| DataError::InvalidArgument("Invalid initial snapshot".into()))?;
    let mut tx = pool.begin().await?;
    if let Some((owner, token)) = lease {
        ac_data::game::lockstep_session_repository::fence(&mut tx, owner, token).await?;
    }
    if let Some(saved) =
        lockstep_result_repository::lock_and_find(&mut tx, &start.session_id).await?
    {
        if saved.initial_hash != start.initial_hash
            || saved.confirmed_input_hash != verified.confirmed_input_hash
            || saved.simulation_version != start.simulation_version
            || saved.participants != start.participants
            || saved.confirmed_frames != verified.frames as i32
        {
            return Err(DataError::InvalidArgument(
                "Conflicting completed battle".into(),
            ));
        }
        return serde_json::from_str(&saved.result_json)
            .map_err(|_| DataError::InvalidArgument("Invalid stored result".into()));
    }
    if let Some((owner, _)) = lease {
        let checkpoints = ac_data::game::lockstep_session_repository::replay_checkpoints(
            &mut tx,
            owner,
            &start.session_id,
            &start.initial_hash,
            verified.frames,
        )
        .await?;
        if start.state_hash_version.is_some() {
            let ledger: crate::lockstep_checkpoint::CheckpointLedger =
                serde_json::from_str(&checkpoints).map_err(|_| {
                    DataError::InvalidArgument("Invalid durable checkpoints".into())
                })?;
            ledger
                .require_complete(verified.frames as usize)
                .map_err(|_| {
                    DataError::InvalidArgument("Durable checkpoint agreement required".into())
                })?;
        }
    }
    let left_outcome = match verified.loser {
        Some(VerifiedLoser::LeftPlayer) => ResultType::Lose,
        Some(VerifiedLoser::RightPlayer) => ResultType::Win,
        None => ResultType::Draw,
    };
    let mmr = if statistics.session_type == SessionType::Pve {
        ResultMmr {
            rating_a: 0,
            rating_b: 0,
            new_a: 0,
            new_b: 0,
        }
    } else {
        mmr_service::update_match_result_in_transaction(
            &mut tx,
            start.participants[0],
            start.participants[1],
            left_outcome,
        )
        .await?
    };
    let statistic_game_id =
        statistic_repository::save_game_result_dto(&mut tx, &statistics, server_version).await?;
    if !start.session_id.contains("debug") {
        if statistics.session_type == SessionType::Pve
            && verified.loser == Some(VerifiedLoser::RightPlayer)
        {
            user_scenario_repository::mark_finished(
                &mut *tx,
                start.participants[0],
                initial["scenarioId"].as_i64(),
            )
            .await?;
        }
        if let Some(winner) = statistics.win_user_id.filter(|id| *id > 0) {
            user_repository::increment_total_wins(&mut *tx, winner).await?;
            let loser = statistics.loss_user_id.unwrap();
            let hospitality = loser < 0
                && initial["profiles"].as_array().is_some_and(|profiles| {
                    profiles.iter().any(|profile| {
                        profile["userId"].as_i64() == Some(loser)
                            && profile["persona"]["hospitality"] == true
                    })
                });
            if statistics.session_type == SessionType::Practice && hospitality {
                user_repository::advance_novice_progress_for_win(&mut *tx, winner).await?;
            }
        }
    }
    for user in start.participants {
        user_repository::mark_online(&mut *tx, user).await?;
    }
    use ac_sim::game::dto::result::{
        result_dto::ResultDto, result_mmr_dto::ResultMmrDto, result_type::ResultType as WireResult,
    };
    let (left, right) = match left_outcome {
        ResultType::Win => (WireResult::Win, WireResult::Lose),
        ResultType::Lose => (WireResult::Lose, WireResult::Win),
        ResultType::Draw => (WireResult::Draw, WireResult::Draw),
    };
    let result = json!(ResultDto::new(
        left,
        right,
        ResultMmrDto {
            last_left_mmr: mmr.rating_a,
            last_right_mmr: mmr.rating_b,
            new_left_mmr: mmr.new_a,
            new_right_mmr: mmr.new_b,
        }
    ));
    lockstep_result_repository::insert(
        &mut tx,
        &CompletedResult {
            session_id: start.session_id.clone(),
            initial_hash: start.initial_hash.clone(),
            confirmed_input_hash: verified.confirmed_input_hash.clone(),
            simulation_version: start.simulation_version.clone(),
            participants: start.participants,
            confirmed_frames: verified.frames as i32,
            statistic_game_id,
            result_json: result.to_string(),
        },
    )
    .await?;
    ac_data::game::lockstep_session_repository::enqueue_end(&mut tx, &start.session_id).await?;
    tx.commit().await?;
    Ok(result)
}
