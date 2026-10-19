use sqlx::PgExecutor;
use tracing::warn;

use crate::error::DataResult;

const FINISHED_STATE: &str = "FINISHED";

pub async fn update_state<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    scenario_id: i64,
    state: &str,
) -> DataResult<u64> {
    let result =
        sqlx::query("UPDATE user_scenarios SET state = $3 WHERE user_id = $1 AND scenario_id = $2")
            .bind(user_id)
            .bind(scenario_id)
            .bind(state)
            .execute(db)
            .await?;
    Ok(result.rows_affected())
}

/// UserScenarioService.markFinished: UPDATE only, so a missing row is logged and never created.
/// Bots and sessions without a scenario are skipped.
pub async fn mark_finished<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    scenario_id: Option<i64>,
) -> DataResult<()> {
    let Some(scenario_id) = scenario_id else {
        return Ok(());
    };
    if user_id < 0 {
        return Ok(());
    }
    let updated = update_state(db, user_id, scenario_id, FINISHED_STATE).await?;
    if updated == 0 {
        warn!(
            "[UserScenario] No scenario row updated; userId: {}, scenarioId: {}",
            user_id, scenario_id
        );
    }
    Ok(())
}
