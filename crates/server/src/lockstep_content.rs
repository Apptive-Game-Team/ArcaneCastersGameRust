use ac_data::bot::bot_persona::{BotBrainType, BotTemperament, BotTier};
use ac_data::game::lockstep_snapshot::{BattleContentSnapshot, ParticipantSnapshot};
use serde_json::{Value, json};

pub fn initial_state(
    snapshot: &BattleContentSnapshot,
    session_type: ac_sim::game::domain::session_type::SessionType,
    properties: ac_sim::game::config::game_map_properties::GameMapProperties,
    map_random: &mut dyn ac_sim::game::util::random::RandomGenerator,
    random_seed: i64,
) -> ac_data::DataResult<Value> {
    use ac_data::error::DataError;
    use ac_sim::game::config::game_map_properties::Selection;
    use ac_sim::game::domain::map::game_map::GameMap;
    use ac_sim::game::domain::map::game_map_selector::{GameMapSelector, ScenarioMapTypes};
    use ac_sim::game::domain::session_type::SessionType;

    if (session_type == SessionType::PVE) != snapshot.pve.is_some() {
        return Err(DataError::InvalidArgument(
            "PVE snapshot does not match session type".into(),
        ));
    }
    struct ScenarioMap(Option<GameMap>);
    impl ScenarioMapTypes for ScenarioMap {
        fn find_map_type(&self, _: i64) -> Option<GameMap> {
            self.0
        }
    }
    let scenario_map = snapshot
        .scenario_map
        .as_deref()
        .map(|name| {
            GameMap::value_of(name)
                .ok_or_else(|| DataError::InvalidArgument("Unknown scenario map".into()))
        })
        .transpose()?;
    let map = GameMapSelector::new(properties, map_random, &ScenarioMap(scenario_map))
        .choose(session_type, snapshot.pve.as_ref().map(|(id, _)| *id));
    let mut fields = content_fields(snapshot)?;
    fields["schemaVersion"] = json!(1);
    fields["randomSeed"] = json!(random_seed);
    fields["sessionType"] = json!(match session_type {
        SessionType::PVP => "PVP",
        SessionType::Practice => "Practice",
        SessionType::PVE => "PVE",
        SessionType::Playground => "Playground",
    });
    fields["map"] = json!(match map {
        GameMap::Grassland => "Grassland",
        GameMap::River => "River",
        GameMap::Fortress => "Fortress",
        GameMap::Gate => "Gate",
        GameMap::Forest => "Forest",
    });
    // 이미 소비한 맵 동전의 결과를 공유한다. 클라이언트가 별도 난수를 뽑지 않는다.
    let coin = if properties.selection == Selection::Random
        && matches!(session_type, SessionType::PVP | SessionType::Practice)
    {
        Some(map == GameMap::River)
    } else {
        None
    };
    fields["mapPolicy"] = json!({
        "selection": match properties.selection { Selection::Random => "Random", Selection::Grassland => "Grassland", Selection::River => "River" },
        "coin": coin,
        "scenarioMap": scenario_map.map(|value| match value {
            GameMap::Grassland => "Grassland", GameMap::River => "River", GameMap::Fortress => "Fortress", GameMap::Gate => "Gate", GameMap::Forest => "Forest"
        })
    });
    Ok(fields)
}

// BattleInitialState의 content/tags 계약이다. DB float 값은 이 단계 전에 raw로 변환한다.
pub fn content_fields(snapshot: &BattleContentSnapshot) -> ac_data::DataResult<Value> {
    let parameters: Vec<Value> = snapshot
        .parameters
        .iter()
        .map(|(key, raw)| json!({"key":key,"rawValue":raw}))
        .collect();
    let magics: Vec<Value> = snapshot
        .magics
        .iter()
        .map(|magic| {
            let element = match magic.element.as_str() {
                "FIRE" => "Fire",
                "WATER" => "Water",
                "NATURE" => "Nature",
                "LIGHTNING" => "Lightning",
                "ROCK" => "Rock",
                "WIND" => "Wind",
                _ => "None",
            };
            json!({"id":magic.id,"name":magic.name,"element":element})
        })
        .collect();
    let magic_tags: Vec<Value> = snapshot
        .magic_tags
        .iter()
        .map(|(id, tags)| json!({"magicId":id,"tags":tags}))
        .collect();
    let object_tags: Vec<Value> = snapshot
        .object_tags
        .iter()
        .map(|(name, tags)| json!({"gameObjectName":name,"tags":tags}))
        .collect();
    let counter_rules: Vec<Value> = snapshot.counter_rules.iter().map(|((attacker, target), weight)| json!({"attackerTag":attacker,"targetTag":target,"weightRaw":weight})).collect();
    let pve = snapshot
        .pve
        .as_ref()
        .map(|(id, scenario)| crate::lockstep_pve::snapshot(*id, scenario))
        .transpose()?;
    Ok(json!({
        "scenarioId":snapshot.pve.as_ref().map(|(id, _)| id),"pve":pve,
        "leftDeck":snapshot.profiles[0].selected_deck,"rightDeck":snapshot.profiles[1].selected_deck,
        "profiles":snapshot.profiles.iter().map(profile).collect::<Vec<_>>(),
        "content": {"schemaVersion":1,"parameters":parameters,"magics":magics,
            "leftOwnedMagicIds":snapshot.left_owned_magic_ids,"rightOwnedMagicIds":snapshot.right_owned_magic_ids},
        "tags": {"magicTags":magic_tags,"objectTags":object_tags,"counterRules":counter_rules}
    }))
}

fn profile(value: &ParticipantSnapshot) -> Value {
    let persona = value.persona.as_ref().map(|snapshot| {
        let p = &snapshot.persona;
        let tier = match p.tier { BotTier::Hospitality => "Hospitality", BotTier::Intro => "Intro", BotTier::Beginner => "Beginner", BotTier::Intermediate => "Intermediate", BotTier::Advanced => "Advanced", BotTier::Elite => "Elite" };
        let temperament = match p.temperament { BotTemperament::Warm => "Warm", BotTemperament::Smug => "Smug", BotTemperament::Timid => "Timid", BotTemperament::Stoic => "Stoic" };
        let brain = match p.brain_type { BotBrainType::Rule => "Rule", BotBrainType::Jev => "Jev", BotBrainType::Openrouter => "Openrouter" };
        json!({"name":p.name,"tier":tier,"thinkingTimeMs":p.thinking_time_ms,
            "reactionIntervalFrames":p.reaction_interval_frames,"counterAggressionRaw":snapshot.counter_aggression_raw,
            "enabled":p.enabled,"hospitality":p.hospitality,"temperament":temperament,
            "brainType":brain,"llmModel":p.llm_model})
    });
    json!({"userId":value.user_id,"noviceProgressRaw":value.novice_progress_raw,"persona":persona})
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_data::game::magic_repository::MagicInfo;
    use std::collections::BTreeMap;

    #[test]
    fn lockstep_content_uses_client_names_integer_raw_and_ordered_tags() {
        let snapshot = BattleContentSnapshot {
            pve: None,
            scenario_map: None,
            profiles: [
                ParticipantSnapshot {
                    user_id: 11,
                    selected_deck: vec![7, 7],
                    novice_progress_raw: 2_147_483_648,
                    persona: None,
                },
                ParticipantSnapshot {
                    user_id: -2,
                    selected_deck: vec![7],
                    novice_progress_raw: 4_294_967_296,
                    persona: Some(ac_data::game::lockstep_snapshot::PersonaSnapshot {
                        persona: ac_data::bot::bot_persona::BotPersona::default_persona(),
                        counter_aggression_raw: 1_073_741_824,
                    }),
                },
            ],
            parameters: BTreeMap::from([("precision".into(), 9_007_199_254_740_993)]),
            magics: vec![MagicInfo {
                id: 7,
                name: "fire_shot".into(),
                element: "FIRE".into(),
            }],
            left_owned_magic_ids: vec![7],
            right_owned_magic_ids: vec![],
            magic_tags: BTreeMap::from([(7, ["z".into(), "a".into()].into())]),
            object_tags: BTreeMap::from([("player".into(), ["unit".into()].into())]),
            counter_rules: BTreeMap::from([(("a".into(), "unit".into()), -4_294_967_297)]),
        };
        let fields = content_fields(&snapshot).unwrap();
        assert_eq!(fields["leftDeck"], json!([7, 7]));
        assert_eq!(fields["rightDeck"], json!([7]));
        assert_eq!(fields["profiles"][0]["userId"], 11);
        assert!(fields["profiles"][0]["persona"].is_null());
        assert_eq!(fields["profiles"][1]["persona"]["tier"], "Beginner");
        assert_eq!(fields["profiles"][1]["persona"]["brainType"], "Rule");
        assert_eq!(fields["profiles"][1]["persona"]["temperament"], "Warm");
        assert_eq!(
            fields["profiles"][1]["persona"]["counterAggressionRaw"],
            1_073_741_824
        );
        let encoded = serde_json::to_string(&fields).unwrap();
        assert!(encoded.contains("9007199254740993"));
        let round_trip: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            round_trip["content"]["parameters"][0]["rawValue"].as_i64(),
            Some(9_007_199_254_740_993)
        );
        assert_eq!(fields["content"]["magics"][0]["element"], "Fire");
        assert_eq!(fields["content"]["leftOwnedMagicIds"], json!([7]));
        assert_eq!(fields["content"]["rightOwnedMagicIds"], json!([]));
        assert_eq!(fields["tags"]["magicTags"][0]["tags"], json!(["a", "z"]));
        assert_eq!(fields["tags"]["objectTags"][0]["gameObjectName"], "player");
        assert_eq!(
            fields["tags"]["counterRules"][0]["weightRaw"].as_i64(),
            Some(-4_294_967_297)
        );
        use ac_sim::game::config::game_map_properties::{GameMapProperties, Selection};
        use ac_sim::game::domain::session_type::SessionType;
        use ac_sim::game::util::random::JavaRandom;
        let mut random = JavaRandom::new(42);
        let properties = GameMapProperties::new(Some(Selection::River));
        let initial = initial_state(
            &snapshot,
            SessionType::Practice,
            properties,
            &mut random,
            i64::MIN,
        )
        .unwrap();
        assert_eq!(initial["schemaVersion"], 1);
        assert_eq!(initial["randomSeed"].as_i64(), Some(i64::MIN));
        assert_eq!(initial["sessionType"], "Practice");
        assert_eq!(initial["map"], "River");
        assert_eq!(
            initial["mapPolicy"],
            json!({"selection":"River","coin":null,"scenarioMap":null})
        );
        let randomized = initial_state(
            &snapshot,
            SessionType::PVP,
            GameMapProperties::default(),
            &mut random,
            42,
        )
        .unwrap();
        assert_eq!(randomized["mapPolicy"]["selection"], "Random");
        assert_eq!(
            randomized["mapPolicy"]["coin"],
            randomized["map"] == "River"
        );
        assert!(initial_state(&snapshot, SessionType::PVE, properties, &mut random, 1).is_err());
        let mut snapshot = snapshot;
        snapshot.pve = Some((
            7,
            ac_data::game::pve_scenario_repository::PveScenario {
                objectives: vec![],
                installers: vec![],
                events: vec![],
                shields: vec![],
                rules: ac_data::game::pve_scenario_repository::PveScenarioRules {
                    win_condition: "Survive".into(),
                    survive_seconds: Some(30),
                },
            },
        ));
        snapshot.scenario_map = Some("FOREST".into());
        let initial = initial_state(
            &snapshot,
            SessionType::PVE,
            properties,
            &mut random,
            9_007_199_254_740_993,
        )
        .unwrap();
        assert_eq!(initial["map"], "Forest");
        assert_eq!(
            initial["mapPolicy"],
            json!({"selection":"River","coin":null,"scenarioMap":"Forest"})
        );
        assert_eq!(initial["scenarioId"], 7);
        assert_eq!(initial["pve"]["scenarioId"], 7);
        assert_eq!(initial["randomSeed"].as_i64(), Some(9_007_199_254_740_993));
        snapshot.scenario_map = None;
        assert_eq!(
            initial_state(&snapshot, SessionType::PVE, properties, &mut random, 1).unwrap()["map"],
            "Grassland"
        );
        snapshot.scenario_map = Some("UNKNOWN".into());
        assert!(initial_state(&snapshot, SessionType::PVE, properties, &mut random, 1).is_err());
    }
}
