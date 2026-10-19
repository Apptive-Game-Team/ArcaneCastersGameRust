//! SQL integration tests. They run only when `AC_TEST_DATABASE_URL` points at a throwaway
//! Postgres loaded with the Flyway migrations, for example
//! `jdbc:postgresql://127.0.0.1:55432/wo?user=wo&password=wo`. Never point it at a shared or
//! production database: the tests insert and delete rows.

use ac_data::auth::user_repository as users;
use ac_data::bot::bot_persona::{BotPersonaRequest, BotTemperament, BotTier};
use ac_data::bot::{bot_persona_repository, bot_persona_service};
use ac_data::game::mmr_service::{self, ResultType};
use ac_data::game::{
    magic_repository, parameter_repository, parameter_service::ParameterService,
    pve_scenario_repository, tag_repository::TagRepository, user_scenario_repository,
};
use ac_data::server::server_identity::ServerIdentity;
use ac_data::server::server_repository::ServerState;
use ac_data::server::server_status_service::ServerStatusService;
use ac_data::statistic::game_result::{
    GameOutcome, GameResult, GameSessionStatus, SessionType, StatisticDeck, StatisticMagic,
    UpdateTimeStatistic,
};
use ac_data::statistic::game_session_record_service::GameSessionRecordService;
use ac_data::statistic::statistic_repository;
use ac_data::{PgPool, connect};
use sqlx::Row;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("AC_TEST_DATABASE_URL").ok()?;
    Some(connect(&url, "", "").await.expect("connect"))
}

fn unique() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

#[tokio::test]
async fn users_mmr_and_novice_progress() {
    let Some(pool) = pool().await else { return };
    let base = 9_000_000_000 + unique() % 1_000_000;
    let (a, b) = (base, base + 1);
    for id in [a, b] {
        sqlx::query("INSERT INTO users(id) VALUES($1)")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }

    assert_eq!(users::get_mmr(&pool, a).await.unwrap(), Some(1000));
    assert_eq!(users::get_mmr(&pool, -424242).await.unwrap(), None);
    let result = mmr_service::update_match_result(&pool, a, b, ResultType::Win)
        .await
        .unwrap();
    assert_eq!((result.new_a, result.new_b), (1010, 990));
    assert_eq!(users::get_mmr(&pool, b).await.unwrap(), Some(990));

    users::update_status(&pool, a, users::UserStatus::OnPlaying)
        .await
        .unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
        .bind(a)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "OnPlaying");
    users::mark_online(&pool, a).await.unwrap();
    users::increment_total_wins(&pool, a).await.unwrap();
    let wins: i32 = sqlx::query_scalar("SELECT total_wins FROM users WHERE id = $1")
        .bind(a)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(wins, 1);

    assert_eq!(users::novice_progress(&pool, a).await.unwrap(), 0.5);
    users::advance_novice_progress_for_win(&pool, a)
        .await
        .unwrap();
    assert_eq!(users::novice_progress(&pool, a).await.unwrap(), 0.65);
    for _ in 0..5 {
        users::advance_novice_progress_for_win(&pool, a)
            .await
            .unwrap();
    }
    assert_eq!(users::novice_progress(&pool, a).await.unwrap(), 1.0);
    assert!(
        !users::advance_novice_progress(&pool, a, 0.15)
            .await
            .unwrap()
    );
    assert_eq!(users::novice_progress(&pool, -5).await.unwrap(), 1.0);

    // mark_finished is UPDATE only; a missing row is just a warning.
    user_scenario_repository::mark_finished(&pool, a, Some(-1))
        .await
        .unwrap();
    let scenario_id: i64 = sqlx::query_scalar("INSERT INTO scenarios DEFAULT VALUES RETURNING id")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_scenarios(user_id, scenario_id) VALUES($1, $2)")
        .bind(a)
        .bind(scenario_id)
        .execute(&pool)
        .await
        .unwrap();
    user_scenario_repository::mark_finished(&pool, a, Some(scenario_id))
        .await
        .unwrap();
    let state: String =
        sqlx::query_scalar("SELECT state FROM user_scenarios WHERE scenario_id = $1")
            .bind(scenario_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, "FINISHED");
    assert!(
        pve_scenario_repository::find_by_id(&pool, scenario_id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        pve_scenario_repository::find_map_type(&pool, scenario_id)
            .await
            .unwrap(),
        None
    );

    sqlx::query("DELETE FROM scenarios WHERE id = $1")
        .bind(scenario_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![a, b])
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn bot_persona_crud_with_enum_casts() {
    let Some(pool) = pool().await else { return };
    let user_id = -(9_000_000_000 + unique() % 1_000_000);
    sqlx::query("INSERT INTO users(id) VALUES($1)")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

    let request = BotPersonaRequest {
        user_id,
        name: "Test Bot".into(),
        tier: BotTier::Elite,
        thinking_time_ms: -5,
        reaction_interval_frames: 0,
        counter_aggression: 3.0,
        enabled: None,
        hospitality: Some(true),
        temperament: None,
    };
    let created = bot_persona_service::create(&pool, &request).await.unwrap();
    assert_eq!(created.tier, BotTier::Elite);
    assert_eq!(created.temperament, BotTemperament::Warm);
    assert_eq!(created.thinking_time_ms, 0);
    assert_eq!(created.reaction_interval_frames, 1);
    assert_eq!(created.counter_aggression, 1.0);
    assert!(created.enabled && created.hospitality);

    let updated = bot_persona_service::update(
        &pool,
        user_id,
        &BotPersonaRequest {
            tier: BotTier::Intro,
            temperament: Some(BotTemperament::Smug),
            enabled: Some(false),
            ..request.clone()
        },
    )
    .await
    .unwrap();
    assert_eq!(updated.tier, BotTier::Intro);
    assert_eq!(updated.temperament, BotTemperament::Smug);
    assert!(!updated.enabled);
    assert!(
        bot_persona_repository::find_all(&pool)
            .await
            .unwrap()
            .iter()
            .any(|persona| persona.user_id == user_id)
    );
    assert!(
        bot_persona_service::update(
            &pool,
            user_id,
            &BotPersonaRequest {
                user_id: user_id - 1,
                ..request.clone()
            }
        )
        .await
        .is_err()
    );

    bot_persona_service::delete(&pool, user_id).await.unwrap();
    assert!(bot_persona_service::delete(&pool, user_id).await.is_err());
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn server_status_upsert_keeps_target_bot_sessions() {
    let Some(pool) = pool().await else { return };
    let domain = format!("test-{}.invalid", unique());
    let identity = ServerIdentity::new(
        "https",
        domain.clone(),
        7777,
        50,
        Some("http://x:8080/".into()),
    );
    let service = ServerStatusService::new(pool.clone(), identity, "instance-1".into());

    service
        .set_server_status(ServerState::Active)
        .await
        .unwrap();
    let row = sqlx::query(
        "SELECT type, state, session_count, max_sessions, instance_id, internal_base_url, \
                last_heartbeat_at IS NOT NULL AS beat \
         FROM servers WHERE domain = $1",
    )
    .bind(&domain)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.get::<String, _>("type"), "GAME");
    assert_eq!(row.get::<String, _>("state"), "ACTIVE");
    assert_eq!(row.get::<i32, _>("session_count"), 0);
    assert_eq!(row.get::<i32, _>("max_sessions"), 50);
    assert_eq!(row.get::<String, _>("internal_base_url"), "http://x:8080");
    assert!(row.get::<bool, _>("beat"));

    // The admin sets the override; a heartbeat must not undo it.
    sqlx::query("UPDATE servers SET target_bot_sessions = 7 WHERE domain = $1")
        .bind(&domain)
        .execute(&pool)
        .await
        .unwrap();
    service.publish_heartbeat(12).await.unwrap();
    assert_eq!(service.find_target_bot_sessions().await.unwrap(), Some(7));
    let count: i32 = sqlx::query_scalar("SELECT session_count FROM servers WHERE domain = $1")
        .bind(&domain)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 12);

    // Draining keeps the count; Inactive zeroes it.
    service
        .set_server_status(ServerState::Draining)
        .await
        .unwrap();
    let count: i32 = sqlx::query_scalar("SELECT session_count FROM servers WHERE domain = $1")
        .bind(&domain)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 12);
    service
        .set_server_status(ServerState::Inactive)
        .await
        .unwrap();
    let count: i32 = sqlx::query_scalar("SELECT session_count FROM servers WHERE domain = $1")
        .bind(&domain)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    sqlx::query("DELETE FROM servers WHERE domain = $1")
        .bind(&domain)
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn statistics_and_session_records() {
    let Some(pool) = pool().await else { return };
    let base = 9_100_000_000 + unique() % 1_000_000;
    let (a, b) = (base, base + 1);
    for id in [a, b] {
        sqlx::query("INSERT INTO users(id) VALUES($1)")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let magics = magic_repository::get_all_magic(&pool).await.unwrap();
    let magic_id = magics.first().expect("magics are seeded").id;

    let result = GameResult {
        session_type: SessionType::Pve,
        outcome: GameOutcome::Win,
        win_user_id: Some(a),
        loss_user_id: Some(b),
        duration_seconds: 61,
        decks: vec![StatisticDeck {
            magic_id,
            user_id: a,
            count: 2,
        }],
        magics: vec![StatisticMagic {
            magic_id,
            user_id: a,
            count: 3,
        }],
        update_times: vec![("PhysicSystem".into(), {
            let mut s = UpdateTimeStatistic::default();
            s.add_interval(1000);
            s
        })],
    };
    let game_id = statistic_repository::save_game_result(&pool, &result, "9.9.9")
        .await
        .unwrap();
    let outcome: String = sqlx::query_scalar("SELECT outcome FROM statistic_games WHERE id = $1")
        .bind(game_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(outcome, "WIN");
    for table in [
        "statistic_game_decks",
        "statistic_game_magics",
        "statistic_update_time",
    ] {
        let n: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {table} WHERE statistic_game_id = $1"
        ))
        .bind(game_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(n, 1, "{table}");
    }

    // One transaction: a failing child row (unknown magic) leaves no game row behind.
    let broken = GameResult {
        decks: vec![StatisticDeck {
            magic_id: -1,
            user_id: a,
            count: 1,
        }],
        ..result.clone()
    };
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM statistic_games")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        statistic_repository::save_game_result(&pool, &broken, "9.9.9")
            .await
            .is_err()
    );
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM statistic_games")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(before, after);

    // Session lifecycle.
    let domain = format!("test-{}.invalid", unique());
    let identity = ServerIdentity::new("https", domain.clone(), 7778, 50, None);
    let old =
        GameSessionRecordService::new(pool.clone(), identity.clone(), "old".into(), "9.9.9".into());
    old.record_start("sess-old", a, b, SessionType::Practice)
        .await;
    let current =
        GameSessionRecordService::new(pool.clone(), identity, "new".into(), "9.9.9".into());
    current
        .record_start("sess-new", a, b, SessionType::Pvp)
        .await;
    current.abandon_leftover_sessions().await;
    let status_of = |session: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT status FROM statistic_game_sessions WHERE session_id = $1",
            )
            .bind(session)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(status_of("sess-old").await, "ABANDONED");
    assert_eq!(status_of("sess-new").await, "IN_PROGRESS");
    current
        .record_end(
            "sess-new",
            GameSessionStatus::Completed,
            Some("WIN"),
            None,
            Some(game_id),
        )
        .await;
    assert_eq!(status_of("sess-new").await, "COMPLETED");
    // A second end is ignored.
    current
        .record_end("sess-new", GameSessionStatus::Abandoned, None, None, None)
        .await;
    assert_eq!(status_of("sess-new").await, "COMPLETED");

    sqlx::query("DELETE FROM statistic_game_sessions WHERE server_domain = $1")
        .bind(&domain)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM statistic_games WHERE id = $1")
        .bind(game_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![a, b])
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn reference_data_reads() {
    let Some(pool) = pool().await else { return };
    let snapshot = parameter_repository::snapshot(&pool).await.unwrap();
    let non_null: Vec<(String, f64)> = sqlx::query_as::<_, (String, String, f64)>(
        "SELECT g.name, p.name, v.value FROM parameter_values v \
         JOIN game_objects g ON g.id = v.game_object_id JOIN parameters p ON p.id = v.parameter_id \
         WHERE v.value IS NOT NULL LIMIT 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .map(|(g, p, v)| (format!("{}.{}", g.to_lowercase(), p), v))
    .collect();
    assert!(!snapshot.is_empty());
    let (key, value) = &non_null[0];
    assert_eq!(snapshot[key], *value);
    let (object, parameter) = key.split_once('.').unwrap();

    let service = ParameterService::new(pool.clone(), tokio::runtime::Handle::current());
    assert_eq!(
        service
            .get_value(&object.to_uppercase(), parameter)
            .await
            .unwrap(),
        *value
    );
    assert_eq!(
        service
            .get_value_or_default("no_such_object", "x", 4.5)
            .await
            .unwrap(),
        4.5
    );
    assert!(service.get_value("no_such_object", "x").await.is_err());

    let magics = magic_repository::get_all_magic(&pool).await.unwrap();
    assert!(!magics.is_empty());
    assert!(magics.iter().all(|m| m.element == m.element.to_uppercase()));

    let tags = TagRepository::new(pool.clone(), tokio::runtime::Handle::current());
    for magic in magics.iter().take(20) {
        let set = tags.get_magic_tags(magic.id).await.unwrap();
        let again = tags.get_magic_tags(magic.id).await.unwrap();
        assert_eq!(set, again);
    }
    let attackers: Vec<String> = sqlx::query_scalar("SELECT name FROM tags LIMIT 3")
        .fetch_all(&pool)
        .await
        .unwrap();
    let weight = tags
        .get_counter_weight(&attackers, &attackers)
        .await
        .unwrap();
    assert!(weight.is_finite());
    assert_eq!(tags.get_counter_weight(&[], &attackers).await.unwrap(), 0.0);
    tags.invalidate_cache();

    let scenario_ids: Vec<i64> =
        sqlx::query_scalar("SELECT DISTINCT scenario_id FROM pve_scenario_installers")
            .fetch_all(&pool)
            .await
            .unwrap();
    for id in scenario_ids {
        let scenario = pve_scenario_repository::find_by_id(&pool, id)
            .await
            .unwrap()
            .expect("scenario with installers");
        assert!(!scenario.installers.is_empty());
        pve_scenario_repository::find_map_type(&pool, id)
            .await
            .unwrap();
    }
}
