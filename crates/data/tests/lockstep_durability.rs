//! 로컬 일회용 PostgreSQL에서 commit/응답 유실/lease 교체/outbox ack 유실을 검증한다.
use ac_data::game::lockstep_session_repository as repository;

#[tokio::test]
#[ignore = "Requires the disposable PostgreSQL on localhost:15441"]
async fn journal_fences_owners_retries_commits_and_redelivers_unacked_endings() {
    let url = std::env::var("AC_LOCKSTEP_DURABILITY_DATABASE_URL").unwrap();
    assert!(url.contains(":15441/") && url.ends_with("/lockstep_snapshot_test"));
    let schema = format!(
        "durability_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let admin = ac_data::PgPool::connect(&url).await.unwrap();
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let search = format!("SET search_path TO {schema}");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .after_connect(move |connection, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query(&search).execute(connection).await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .unwrap();
    let migration =
        std::fs::read_to_string(std::env::var("AC_LOCKSTEP_DURABILITY_MIGRATION").unwrap())
            .unwrap();
    sqlx::raw_sql(&migration).execute(&pool).await.unwrap();
    sqlx::query("CREATE TABLE lockstep_completed_results(session_id text PRIMARY KEY)")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repository::acquire(&pool, "host-a", "process-a")
            .await
            .unwrap()
    );
    assert!(
        !repository::acquire(&pool, "host-a", "process-b")
            .await
            .unwrap()
    );
    assert!(
        repository::acquire(&pool, "host-b", "process-b")
            .await
            .unwrap()
    );
    // 갱신은 살아 있는 같은 token만 연장한다. 만료 뒤에는 옛 process가 lease를 재취득하지 못한다.
    assert!(
        repository::acquire(&pool, "renewal-only", "lease-a")
            .await
            .unwrap()
    );
    assert!(
        repository::renew(&pool, "renewal-only", "lease-a")
            .await
            .unwrap()
    );
    assert!(
        !repository::renew(&pool, "renewal-only", "lease-b")
            .await
            .unwrap()
    );
    sqlx::query("UPDATE lockstep_server_leases SET lease_until=clock_timestamp()-interval '1 second' WHERE owner_key='renewal-only'")
        .execute(&pool).await.unwrap();
    assert!(
        !repository::renew(&pool, "renewal-only", "lease-a")
            .await
            .unwrap()
    );
    assert!(
        repository::acquire(&pool, "renewal-only", "lease-b")
            .await
            .unwrap()
    );
    assert!(
        !repository::renew(&pool, "renewal-only", "lease-a")
            .await
            .unwrap()
    );
    sqlx::query("UPDATE lockstep_server_leases SET lease_until=clock_timestamp()-interval '1 second' WHERE owner_key='renewal-only'")
        .execute(&pool).await.unwrap();
    // B까지 만료된 뒤에도 A와 B의 renew는 둘 다 실패한다. 새 owner 인수만 acquire를 쓴다.
    assert!(
        !repository::renew(&pool, "renewal-only", "lease-a")
            .await
            .unwrap()
    );
    assert!(
        !repository::renew(&pool, "renewal-only", "lease-b")
            .await
            .unwrap()
    );
    assert!(
        repository::acquire(&pool, "renewal-only", "lease-c")
            .await
            .unwrap()
    );
    assert!(
        !repository::renew(&pool, "renewal-only", "lease-a")
            .await
            .unwrap()
    );
    let start = r#"{"sessionId":"journal-1","initialStateJson":"{}"}"#;
    repository::create(
        &pool,
        "host-a",
        "process-a",
        repository::NewSession {
            instance: "placement-a",
            session_id: "journal-1",
            attempt: Some("attempt-1"),
            start,
            creation: Some("{}"),
            state: "{}",
        },
    )
    .await
    .unwrap();
    repository::create(
        &pool,
        "host-a",
        "process-a",
        repository::NewSession {
            instance: "placement-a",
            session_id: "journal-1",
            attempt: Some("attempt-1"),
            start,
            creation: Some("{}"),
            state: "{}",
        },
    )
    .await
    .unwrap();
    assert!(
        repository::create(
            &pool,
            "host-a",
            "process-a",
            repository::NewSession {
                instance: "placement-a",
                session_id: "journal-1",
                attempt: Some("attempt-1"),
                start: "{}",
                creation: Some("{}"),
                state: "{}"
            }
        )
        .await
        .is_err()
    );
    let state = r#"{"pending":{"modelRequest":"durable-before-io"}}"#;
    assert_eq!(
        repository::save(&pool, "host-a", "process-a", "journal-1", 0, state, None)
            .await
            .unwrap(),
        1
    );
    // commit 성공 응답을 잃어도 동일 revision/body를 다시 보내면 최초 commit으로 수렴한다.
    assert_eq!(
        repository::save(&pool, "host-a", "process-a", "journal-1", 0, state, None)
            .await
            .unwrap(),
        1
    );
    let frame = r#"{"tick":0,"commands":[]}"#;
    assert_eq!(
        repository::save(
            &pool,
            "host-a",
            "process-a",
            "journal-1",
            1,
            "{}",
            Some((0, frame))
        )
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        repository::save(
            &pool,
            "host-a",
            "process-a",
            "journal-1",
            1,
            "{}",
            Some((0, frame))
        )
        .await
        .unwrap(),
        2
    );
    assert!(
        repository::save(
            &pool,
            "host-a",
            "process-a",
            "journal-1",
            2,
            "{}",
            Some((2, "{}"))
        )
        .await
        .is_err()
    );
    let records = repository::load(&pool, "host-a", "process-a")
        .await
        .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].revision, 2);
    assert_eq!(records[0].frames.len(), 1);
    assert!(
        repository::load(&pool, "host-b", "process-b")
            .await
            .unwrap()
            .is_empty()
    );
    sqlx::query("UPDATE lockstep_server_leases SET lease_until=clock_timestamp()-interval '1 second' WHERE owner_key='host-a'").execute(&pool).await.unwrap();
    assert!(
        repository::acquire(&pool, "host-a", "process-b")
            .await
            .unwrap()
    );
    assert!(
        repository::save(&pool, "host-a", "process-a", "journal-1", 2, "{}", None)
            .await
            .is_err()
    );
    assert_eq!(
        repository::load(&pool, "host-a", "process-b")
            .await
            .unwrap()[0]
            .frames
            .len(),
        1
    );
    let mut tx = pool.begin().await.unwrap();
    repository::enqueue_end(&mut tx, "journal-1").await.unwrap();
    tx.rollback().await.unwrap();
    assert!(
        repository::claim_end(&pool, "host-a", "worker-1")
            .await
            .unwrap()
            .is_none()
    );
    let mut tx = pool.begin().await.unwrap();
    repository::enqueue_end(&mut tx, "journal-1").await.unwrap();
    tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    repository::enqueue_end(&mut tx, "journal-1").await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        repository::claim_end(&pool, "host-a", "worker-1")
            .await
            .unwrap(),
        Some(("journal-1".into(), "placement-a".into()))
    );
    assert!(
        repository::claim_end(&pool, "host-a", "worker-2")
            .await
            .unwrap()
            .is_none()
    );
    // 로비 송신 성공 직후 프로세스가 죽어 ack하지 않은 경우다.
    sqlx::query("UPDATE lockstep_end_outbox SET lease_until=clock_timestamp()-interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repository::claim_end(&pool, "host-a", "worker-2")
            .await
            .unwrap()
            .is_some()
    );
    repository::finish_end(&pool, "journal-1", "worker-1", true)
        .await
        .unwrap();
    let delivered: bool =
        sqlx::query_scalar("SELECT delivered_at IS NOT NULL FROM lockstep_end_outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!delivered);
    repository::finish_end(&pool, "journal-1", "worker-2", true)
        .await
        .unwrap();
    assert!(
        repository::claim_end(&pool, "host-a", "worker-3")
            .await
            .unwrap()
            .is_none()
    );
    let attempts: i32 = sqlx::query_scalar("SELECT attempts FROM lockstep_end_outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(attempts, 2);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
