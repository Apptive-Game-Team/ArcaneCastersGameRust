use ac_data::auth::user_repository;
use ac_data::game::lockstep_result_repository::{self, CompletedResult};
use ac_data::game::mmr_service::{self, ResultType};
use ac_data::statistic::game_result::{GameOutcome, GameResult, SessionType};
use ac_data::statistic::statistic_repository;
use sqlx::Acquire;

#[tokio::test]
#[ignore = "Requires a disposable AC_LOCKSTEP_TEST_DATABASE_URL"]
async fn ratings_and_statistics_commit_or_roll_back_together() {
    let url = std::env::var("AC_LOCKSTEP_TEST_DATABASE_URL").unwrap();
    assert!(url.ends_with("/lockstep_snapshot_test"));
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    // 연결 전용 임시 테이블로 실패를 주입한다. 실제 스키마/사용자 행은 변경하지 않는다.
    sqlx::raw_sql("CREATE TEMP TABLE users(id bigint PRIMARY KEY, mmr smallint NOT NULL);
        INSERT INTO users VALUES(11,1000),(22,1000),(-3,1000);
        CREATE TEMP TABLE statistic_games(id bigserial PRIMARY KEY, outcome text, win_user_id bigint,
        loss_user_id bigint, duration bigint, game_type text, server_version text CHECK(server_version <> 'reject'), event_schema_version int);")
        .execute(&mut *conn).await.unwrap();
    // 저장 함수의 기존 enum cast를 그대로 사용한다.
    sqlx::raw_sql("CREATE TYPE pg_temp.game_type AS ENUM('PVP','Practice','PVE')")
        .execute(&mut *conn)
        .await
        .unwrap();
    let migration =
        std::fs::read_to_string(std::env::var("AC_LOCKSTEP_RESULT_MIGRATION").unwrap()).unwrap();
    assert!(migration.contains("CREATE TABLE lockstep_completed_results"));
    sqlx::raw_sql(&migration.replacen(
        "CREATE TABLE lockstep_completed_results",
        "CREATE TEMP TABLE lockstep_completed_results",
        1,
    ))
    .execute(&mut *conn)
    .await
    .unwrap();
    let result = GameResult {
        session_type: SessionType::Pvp,
        outcome: GameOutcome::Win,
        win_user_id: Some(11),
        loss_user_id: Some(22),
        duration_seconds: 2,
        decks: vec![],
        magics: vec![],
        update_times: vec![],
    };
    let mut tx = conn.begin().await.unwrap();
    assert!(
        lockstep_result_repository::lock_and_find(&mut tx, "transaction-test")
            .await
            .unwrap()
            .is_none()
    );
    let mmr = mmr_service::update_match_result_in_transaction(&mut tx, 11, 22, ResultType::Win)
        .await
        .unwrap();
    assert_eq!((mmr.new_a, mmr.new_b), (1010, 990));
    assert!(
        statistic_repository::save_game_result_dto(&mut tx, &result, "reject")
            .await
            .is_err()
    );
    tx.rollback().await.unwrap();
    assert_eq!(
        user_repository::get_mmr(&mut *conn, 11).await.unwrap(),
        Some(1000)
    );
    assert_eq!(
        user_repository::get_mmr(&mut *conn, 22).await.unwrap(),
        Some(1000)
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM statistic_games")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let mut tx = conn.begin().await.unwrap();
    assert!(
        lockstep_result_repository::lock_and_find(&mut tx, "transaction-test")
            .await
            .unwrap()
            .is_none()
    );
    mmr_service::update_match_result_in_transaction(&mut tx, 11, 22, ResultType::Win)
        .await
        .unwrap();
    let statistic_game_id = statistic_repository::save_game_result_dto(&mut tx, &result, "test")
        .await
        .unwrap();
    let completed = CompletedResult {
        session_id: "transaction-test".into(),
        initial_hash: "a".repeat(64),
        confirmed_input_hash: "b".repeat(64),
        simulation_version: "lockstep-v1".into(),
        participants: [11, 22],
        confirmed_frames: 40,
        statistic_game_id,
        result_json: "{\"leftPlayer\": \"Win\"}".into(),
    };
    lockstep_result_repository::insert(&mut tx, &completed)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let mut retry = conn.begin().await.unwrap();
    assert_eq!(
        lockstep_result_repository::lock_and_find(&mut retry, "transaction-test")
            .await
            .unwrap(),
        Some(completed)
    );
    retry.commit().await.unwrap();
    assert_eq!(
        user_repository::get_mmr(&mut *conn, 11).await.unwrap(),
        Some(1010)
    );
    assert_eq!(
        user_repository::get_mmr(&mut *conn, 22).await.unwrap(),
        Some(990)
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM statistic_games")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let mut tx = conn.begin().await.unwrap();
    let mmr = mmr_service::update_match_result_in_transaction(&mut tx, 22, -3, ResultType::Lose)
        .await
        .unwrap();
    assert_eq!(mmr.new_a, 990);
    assert!(mmr.new_b > 1000);
    tx.commit().await.unwrap();
    assert_eq!(
        user_repository::get_mmr(&mut *conn, 22).await.unwrap(),
        Some(990)
    );
    assert_eq!(
        user_repository::get_mmr(&mut *conn, -3).await.unwrap(),
        Some(mmr.new_b)
    );
    drop(conn);
    pool.close().await;
}
