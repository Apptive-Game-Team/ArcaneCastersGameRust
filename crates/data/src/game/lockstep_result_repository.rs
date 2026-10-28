use sqlx::{Postgres, Row, Transaction};

use crate::error::DataResult;

#[derive(Debug, PartialEq, Eq)]
pub struct CompletedResult {
    pub session_id: String,
    pub initial_hash: String,
    pub confirmed_input_hash: String,
    pub simulation_version: String,
    pub participants: [i64; 2],
    pub confirmed_frames: i32,
    pub statistic_game_id: i64,
    pub result_json: String,
}

/// 재시작 후에도 참가자는 저장된 결과를 읽을 수 있다. 보상 갱신은 하지 않는다.
pub async fn find_result_for_member(
    pool: &crate::PgPool,
    session_id: &str,
    member_id: i64,
) -> DataResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT result_json::text FROM lockstep_completed_results
         WHERE session_id=$1 AND $2 > 0 AND (left_user_id=$2 OR right_user_id=$2)",
    )
    .bind(session_id)
    .bind(member_id)
    .fetch_optional(pool)
    .await?)
}

/// 호출자가 관리자 관전 권한을 확인한 뒤 저장된 결과만 조회한다.
pub async fn find_result_for_spectator(
    pool: &crate::PgPool,
    session_id: &str,
) -> DataResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT result_json::text FROM lockstep_completed_results WHERE session_id=$1",
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await?)
}

/// 아직 행이 없는 최초 요청도 같은 세션의 완료 transaction과 직렬화한다.
/// 호출자는 반환값이 있으면 MMR/통계/보상을 갱신하지 않고 저장된 결과를 반환해야 한다.
pub async fn lock_and_find(
    tx: &mut Transaction<'_, Postgres>,
    session_id: &str,
) -> DataResult<Option<CompletedResult>> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(session_id)
        .execute(&mut **tx)
        .await?;
    let row = sqlx::query("SELECT session_id, initial_hash, confirmed_input_hash, simulation_version, left_user_id, right_user_id,
        confirmed_frames, statistic_game_id, result_json::text AS result_json FROM lockstep_completed_results WHERE session_id=$1")
        .bind(session_id).fetch_optional(&mut **tx).await?;
    row.map(|row| {
        Ok(CompletedResult {
            session_id: row.try_get("session_id")?,
            initial_hash: row.try_get("initial_hash")?,
            confirmed_input_hash: row.try_get("confirmed_input_hash")?,
            simulation_version: row.try_get("simulation_version")?,
            participants: [row.try_get("left_user_id")?, row.try_get("right_user_id")?],
            confirmed_frames: row.try_get("confirmed_frames")?,
            statistic_game_id: row.try_get("statistic_game_id")?,
            result_json: row.try_get("result_json")?,
        })
    })
    .transpose()
}

/// lock_and_find가 빈 결과를 반환한 transaction 안에서 보상/통계와 함께 저장한다.
pub async fn insert(
    tx: &mut Transaction<'_, Postgres>,
    result: &CompletedResult,
) -> DataResult<()> {
    sqlx::query("INSERT INTO lockstep_completed_results(session_id,initial_hash,simulation_version,left_user_id,right_user_id,
        confirmed_frames,statistic_game_id,result_json,confirmed_input_hash) VALUES($1,$2,$3,$4,$5,$6,$7,$8::jsonb,$9)")
        .bind(&result.session_id).bind(&result.initial_hash).bind(&result.simulation_version)
        .bind(result.participants[0]).bind(result.participants[1]).bind(result.confirmed_frames)
        .bind(result.statistic_game_id).bind(&result.result_json).bind(&result.confirmed_input_hash).execute(&mut **tx).await?;
    Ok(())
}
