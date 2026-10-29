//! 실제 서비스 migration으로 만든 로컬 fixture의 읽기 계약을 검사한다. 세션을 만들거나 보상을 쓰지 않는다.
use ac_data::error::DataError;

fn classification(error: DataError) -> String {
    match error {
        DataError::Sql(sqlx::Error::Database(error)) => format!(
            "SqlDatabase SQLSTATE={}",
            error.code().as_deref().unwrap_or("unknown")
        ),
        DataError::Sql(sqlx::Error::ColumnDecode { index, source }) => {
            format!("SqlColumnDecode column={index} type={source}")
        }
        DataError::Sql(sqlx::Error::ColumnNotFound(column)) => {
            format!("SqlColumnNotFound column={column}")
        }
        DataError::Sql(_) => "SqlOther".into(),
        DataError::InvalidArgument(message) => format!("InvalidArgument {message}"),
        DataError::Config(_) => "Config".into(),
    }
}

#[tokio::test]
#[ignore = "Requires the explicit local fullschema fixture on port15442"]
async fn fullschema_snapshot_reads_selected_decks_and_fits_the_initial_wire_limit() {
    let url = std::env::var("AC_LOCKSTEP_FULLSCHEMA_DATABASE_URL").unwrap();
    assert!(
        url.starts_with("postgresql://")
            && url.contains("@127.0.0.1:15442/")
            && url.ends_with("/lockstep_ui")
    );
    let pool = ac_data::PgPool::connect(&url)
        .await
        .unwrap_or_else(|_| panic!("local fullschema database connection failed"));
    let snapshot =
        ac_data::game::lockstep_snapshot::load_with_scenario(&pool, 11, 22, None, None, None)
            .await
            .unwrap_or_else(|error| panic!("snapshot stage failed: {}", classification(error)));
    let properties = ac_game_server::game::config::game_map_properties::GameMapProperties {
        selection: ac_game_server::game::config::game_map_properties::Selection::Grassland,
    };
    let mut random = ac_sim::game::util::random::JavaRandom::new(1);
    let initial = ac_game_server::lockstep_content::initial_state(
        &snapshot,
        ac_sim::game::domain::session_type::SessionType::PVP,
        ac_game_server::session::util::session_object_factory::to_sim_map_properties(&properties),
        &mut random,
        1,
    )
    .unwrap_or_else(|error| panic!("content stage failed: {}", classification(error)));
    let bytes = serde_json::to_vec(&initial).unwrap();
    assert!(
        bytes.len() <= 128 * 1024,
        "initial content exceeds the wire limit: bytes={}",
        bytes.len()
    );
    assert_eq!(snapshot.profiles[0].selected_deck, vec![60; 15]);
    assert_eq!(snapshot.profiles[1].selected_deck, vec![60; 15]);
    println!(
        "FULLSCHEMA READONLY PASS magics={} parameters={} initialBytes={} deckLength=15",
        snapshot.magics.len(),
        snapshot.parameters.len(),
        bytes.len()
    );
    pool.close().await;
}
