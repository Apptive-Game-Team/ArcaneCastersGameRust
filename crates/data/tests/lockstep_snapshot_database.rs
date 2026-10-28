use ac_data::game::lockstep_snapshot;
use sqlx::postgres::PgPoolOptions;

#[tokio::test]
#[ignore = "Requires a disposable lockstep_snapshot_test database"]
async fn lockstep_snapshot_reads_content_ownership_tags_and_rejects_invalid_parameters() {
    let url = std::env::var("AC_LOCKSTEP_TEST_DATABASE_URL").expect("disposable test database URL");
    assert!(url.ends_with("/lockstep_snapshot_test"));
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("fixtures/lockstep_snapshot.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let first = lockstep_snapshot::load(&pool, 11, 22).await.unwrap();
    assert!(first.pve.is_none());
    let scenario = lockstep_snapshot::load_with_scenario(&pool, 11, 22, None, None, Some(1))
        .await
        .unwrap();
    assert_eq!(scenario.scenario_map.as_deref(), Some("Forest"));
    let (id, pve) = scenario.pve.as_ref().unwrap();
    assert_eq!(*id, 1);
    assert_eq!(pve.objectives, vec!["a", "b"]);
    assert_eq!(pve.installers[0].installer_id, "a");
    assert_eq!(pve.installers[0].max_hp, Some(100));
    assert_eq!(pve.events[0].lines, vec!["first", "second"]);
    assert!(matches!(
        pve.events[0].actions[0],
        ac_data::game::pve_scenario_repository::PveScenarioAction::SetSpawner {
            interval_seconds: Some(1.25),
            ..
        }
    ));
    assert_eq!(pve.shields[0].source_installer_id, "a");
    assert_eq!(pve.rules.win_condition, "DestroyObjectives");
    let survive = lockstep_snapshot::load_with_scenario(&pool, 11, 22, None, None, Some(2))
        .await
        .unwrap();
    assert!(survive.scenario_map.is_none());
    assert_eq!(survive.pve.unwrap().1.rules.survive_seconds, Some(45));
    assert!(
        lockstep_snapshot::load_with_scenario(&pool, 11, 22, None, None, Some(999))
            .await
            .is_err()
    );
    assert_eq!(first.parameters["player.hp"], 100_i64 << 32);
    assert_eq!(first.parameters["player.speed"], 5_368_709_120);
    assert_eq!(first.parameters["player.optional"], 0);
    assert_eq!(
        first
            .magics
            .iter()
            .map(|magic| magic.id)
            .collect::<Vec<_>>(),
        vec![7, 8]
    );
    assert_eq!(first.left_owned_magic_ids, vec![7, 8]);
    assert_eq!(first.right_owned_magic_ids, vec![8]);
    assert_eq!(first.profiles[0].user_id, 11);
    assert_eq!(first.profiles[0].novice_progress_raw, 644_245_094);
    assert!(first.profiles[0].persona.is_none());
    assert_eq!(
        first.profiles[0]
            .selected_deck
            .iter()
            .filter(|&&id| id == 7)
            .count(),
        2
    );
    assert_eq!(first.profiles[1].selected_deck, vec![8, 8]);
    let bot = lockstep_snapshot::load(&pool, 11, -2).await.unwrap();
    assert_eq!(bot.profiles[1].novice_progress_raw, 4_294_967_296);
    assert_eq!(bot.profiles[1].selected_deck, vec![7; 15]);
    let persona = bot.profiles[1].persona.as_ref().unwrap();
    assert_eq!(persona.counter_aggression_raw, -1_073_741_824);
    assert_eq!(persona.persona.name, "Test Bot");
    assert_eq!(persona.persona.llm_model.as_deref(), Some("model"));
    let absent = lockstep_snapshot::load(&pool, 11, -3).await.unwrap();
    assert_eq!(
        absent.profiles[1].persona.as_ref().unwrap().persona.name,
        "Default Bot"
    );
    assert!(absent.profiles[1].selected_deck.is_empty());
    let chosen = vec![8; 15];
    let other = vec![7; 15];
    let matched = lockstep_snapshot::load_with_decks(&pool, 11, 22, Some(&chosen), Some(&other))
        .await
        .unwrap();
    assert_eq!(matched.profiles[0].selected_deck, chosen);
    assert_eq!(matched.profiles[1].selected_deck, other);
    assert_eq!(matched.right_owned_magic_ids, vec![8]);
    assert!(
        lockstep_snapshot::load_with_decks(&pool, 11, 22, Some(&[7; 14]), None)
            .await
            .is_err()
    );
    assert!(
        lockstep_snapshot::load_with_decks(&pool, 11, 22, Some(&[999; 15]), None)
            .await
            .is_err()
    );
    assert_eq!(
        first.magic_tags[&7]
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["air", "attack"]
    );
    assert_eq!(
        first.object_tags["Player"]
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["unit"]
    );
    assert_eq!(
        first.counter_rules[&("attack".into(), "unit".into())],
        2_147_483_648
    );
    assert_eq!(
        first.counter_rules[&("air".into(), "unit".into())],
        -5_368_709_120
    );
    sqlx::query("UPDATE parameter_values SET value = 2.5 WHERE parameter_id = 2")
        .execute(&pool)
        .await
        .unwrap();
    let next = lockstep_snapshot::load(&pool, 11, 22).await.unwrap();
    assert_eq!(first.parameters["player.speed"], 5_368_709_120);
    assert_eq!(next.parameters["player.speed"], 10_737_418_240);
    let writer_pool = pool.clone();
    let writer = tokio::spawn(async move {
        for index in 0..30 {
            let changed = index % 2 == 1;
            let mut tx = writer_pool.begin().await.unwrap();
            sqlx::query("UPDATE parameter_values SET value = $1 WHERE parameter_id = 1")
                .bind(if changed { 101.0_f64 } else { 100.0_f64 })
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("UPDATE magics SET name = $1 WHERE id = 7")
                .bind(if changed { "fire_changed" } else { "fire_shot" })
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("UPDATE deck_cards SET count = $1 WHERE deck_id = 1 AND magic_id = 7")
                .bind(if changed { 3 } else { 2 })
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("UPDATE pve_scenario_installers SET max_hp = $1 WHERE installer_id = 'a'")
                .bind(if changed { 101 } else { 100 })
                .execute(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.unwrap();
        }
    });
    for _ in 0..30 {
        let snapshot = lockstep_snapshot::load_with_scenario(&pool, 11, 22, None, None, Some(1))
            .await
            .unwrap();
        let changed = snapshot.parameters["player.hp"] == 101_i64 << 32;
        assert_eq!(
            snapshot.pve.as_ref().unwrap().1.installers[0].max_hp,
            Some(if changed { 101 } else { 100 })
        );
        assert_eq!(
            snapshot.profiles[0].selected_deck.len(),
            if changed { 4 } else { 3 }
        );
        assert_eq!(
            snapshot.magics[0].name,
            if changed { "fire_changed" } else { "fire_shot" }
        );
    }
    writer.await.unwrap();
    sqlx::query("UPDATE parameter_values SET value = 'Infinity'::float8 WHERE parameter_id = 2")
        .execute(&pool)
        .await
        .unwrap();
    assert!(lockstep_snapshot::load(&pool, 11, 22).await.is_err());
    assert!(lockstep_snapshot::load(&pool, 11, 11).await.is_err());
    pool.close().await;
}
