//! Port of `J/bot/llm/JevProviderClient.java`.

use ac_sim::game::domain::bot::bot_persona::BotBrainType;

use super::llm_answer::LlmAnswer;
use super::llm_call_failure::LlmCallFailure;
use super::llm_candidates::LlmCandidates;
use super::llm_json::{LlmJsonMap, read_tree};
use super::llm_provider_client::{LlmProviderClient, text};

pub const PLAY_QUESTION: &str = "play";
pub const PLAY_INSTRUCTIONS: &str = "You are a wizard in a real-time lane battle. Each side has a base at \
one end of the lane with 1000 hp; the first base to reach zero loses, so the game is a race between \
the two base hp values. The state lists our hp, the enemy hp, our mana, the pressure on our base (0 \
none, 1 several enemies at the door), every unit with its distance to the base it walks toward and \
the seconds until it starts hitting that base, and a unitGuide that says what each unit type does \
(hp, damage per hit, attack interval, reach, speed, flying). \
Each option is one complete play: a magic and where it lands, with its damage per mana. Damage that \
lands on the enemy base counts directly toward winning; damage on units only matters when those \
units would otherwise reach our base. Pick the play that wins the race: hit the enemy base whenever \
no enemy unit is close to our base, defend with the most damage per mana when one is, and summon \
units that will push to the enemy base. Never pick a play that hits nothing. The STANDARD TACTIC \
play is what a cautious rule bot would do; it often spends mana on units instead of the base. \
Waiting saves mana; never wait while enemy units are close to our base.";

pub const STANCE_QUESTION: &str = "stance";
pub const STANCE_INSTRUCTIONS: &str = "You command a wizard in a real-time lane battle. Each side has a \
base at one end of the lane with 1000 hp; the first base to reach zero loses, so the game is a race \
between the two base hp values. The state lists our hp, the enemy hp, our mana, the pressure on our \
base (0 none, 1 several enemies at the door), every unit with its distance to the base it walks \
toward and the seconds until it starts hitting that base, and a unitGuide that says what each unit \
type does. Code aims every cast; you only choose the plan for the next second, and you are asked \
again every second. Each option says what the plan would do right now. Attack when the enemy base \
is in reach and no enemy unit will hit our base soon, defend when enemy units will reach our base \
before our attack wins the race, and save when a stronger card is close to affordable and nothing \
is coming.";

pub const CARD_INSTRUCTIONS: &str = "You are a wizard in a real-time lane battle. Each side has a base at \
one end of the lane with 1000 hp; the first base to reach zero loses. Mana refills over time up to \
120. The state lists both base hp values, our mana, every unit on the field with its distance to \
the base it walks toward and the seconds until it starts hitting that base, and a unitGuide. \
Each option is one card in our hand: what the card does, what the unit it leaves behind does, and \
what it would do on this board right now. You decide which card to play, or to keep the mana; a \
separate question for each summon asks where to put it, and spells are aimed by code. The hand \
holds at most 6 cards (handSlotsUsed, and copies per card); a card stays in the hand until it is \
played, and every second a free slot draws the next card of the deck, so a card we never play keeps \
blocking a slot, and playing a weak card frees its slot for a better one. Think about what each card \
is for. A unit that never moves only helps where enemies will come; a unit that walks or flies to the enemy base can hit it; a spell is wasted \
on a target that does not matter. Pick the card that does the most for winning on this board now.";

pub const AIM_PREFIX: &str = "aim_";
/// `%s` is the card name.
pub const AIM_INSTRUCTIONS: &str = "If %s is the card played, where should it be put? Each option is a \
spot in one of three lanes or in front of the incoming enemies, with which enemy units are near it \
and, for a unit or building that never moves, how many it reaches from there. Pick the spot where \
what it does helps most.";

/// TypeSafe Jev decision API (api.typesafe.ai; jev-ai.pro relays the same schema with its own
/// keys): one call with one `choice` question, `play`, whose options are complete plays (magic
/// and target together). Jev answers separate questions in parallel, so a magic and its target
/// asked apart would be picked without knowing each other. The body carries only `model`,
/// `state` and `questions`; the API rejects unknown fields.
#[derive(Debug, Clone)]
pub struct JevProviderClient {
    uri: String,
    default_model: String,
    play_instructions: &'static str,
}

impl JevProviderClient {
    pub fn new(url: &str, default_model: &str) -> Self {
        Self::with_instructions(url, default_model, PLAY_INSTRUCTIONS)
    }

    /// `play_instructions` is what the `play` question tells the model about its options.
    pub fn with_instructions(
        url: &str,
        default_model: &str,
        play_instructions: &'static str,
    ) -> Self {
        Self {
            uri: url.to_string(),
            default_model: default_model.to_string(),
            play_instructions,
        }
    }

    /// One `stance` question whose options are the plans in `criteria`.
    pub fn stance_body(
        &self,
        criteria: &LlmJsonMap,
        state: &LlmJsonMap,
        model: &str,
    ) -> Result<String, LlmCallFailure> {
        let mut questions = LlmJsonMap::new();
        questions.put(
            STANCE_QUESTION,
            question(STANCE_INSTRUCTIONS, criteria.clone()),
        );
        body(questions, state, model)
    }

    /// The key jev chose for the `stance` question.
    pub fn parse_stance(&self, body: &str) -> Result<LlmAnswer, LlmCallFailure> {
        parse_choice(STANCE_QUESTION, body)
    }
}

impl LlmProviderClient for JevProviderClient {
    fn r#type(&self) -> BotBrainType {
        BotBrainType::Jev
    }

    fn rule_id(&self) -> &'static str {
        "llm.jev"
    }

    fn uri(&self) -> &str {
        &self.uri
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    fn headers(&self, api_key: &str) -> Vec<(String, String)> {
        vec![
            ("Authorization".to_string(), format!("Bearer {api_key}")),
            ("Content-Type".to_string(), "application/json".to_string()),
        ]
    }

    /// The `play` question, plus one `aim_<card>` question for each card with more than one
    /// place to land. jev answers all of them at once and without seeing each other, so each aim
    /// question is asked as "if this card is played"; only the chosen card's aim is used.
    fn request_body(
        &self,
        candidates: &LlmCandidates,
        model: &str,
    ) -> Result<String, LlmCallFailure> {
        let mut questions = LlmJsonMap::new();
        questions.put(
            PLAY_QUESTION,
            question(self.play_instructions, candidates.criteria()),
        );
        for (key, play) in candidates.plays() {
            if play.aims.len() > 1 {
                let mut criteria = LlmJsonMap::new();
                for (aim_key, aim) in &play.aims {
                    criteria.put(aim_key.as_str(), aim.description.as_str());
                }
                questions.put(
                    format!("{AIM_PREFIX}{key}"),
                    question(&AIM_INSTRUCTIONS.replacen("%s", key, 1), criteria),
                );
            }
        }
        body(questions, candidates.state(), model)
    }

    fn parse_response(&self, body: &str) -> Result<LlmAnswer, LlmCallFailure> {
        parse_choice(PLAY_QUESTION, body)
    }
}

fn question(instructions: &str, criteria: LlmJsonMap) -> LlmJsonMap {
    let mut question = LlmJsonMap::new();
    question.put("type", "choice");
    question.put("instructions", instructions);
    question.put("criteria", criteria);
    question
}

fn body(questions: LlmJsonMap, state: &LlmJsonMap, model: &str) -> Result<String, LlmCallFailure> {
    let mut body = LlmJsonMap::new();
    body.put("model", model);
    body.put("state", state.clone());
    body.put("questions", questions);
    serde_json::to_string(&body)
        .map_err(|error| LlmCallFailure::new(format!("jev request could not be written: {error}")))
}

fn parse_choice(question_id: &str, body: &str) -> Result<LlmAnswer, LlmCallFailure> {
    let tree = read_tree(body).ok_or_else(|| LlmCallFailure::new("jev answer is not JSON"))?;
    let answers = tree.get("answers");
    let play = answers.and_then(|answers| answers.get(question_id));
    let play_key = text(play.and_then(|play| play.get("choice")))
        .ok_or_else(|| LlmCallFailure::new(format!("jev answer has no {question_id} choice")))?;
    let confidence = play
        .and_then(|play| play.get("confidence"))
        .and_then(serde_json::Value::as_f64);
    let aim_key = text(
        answers
            .and_then(|answers| answers.get(format!("{AIM_PREFIX}{play_key}")))
            .and_then(|aim| aim.get("choice")),
    );
    Ok(LlmAnswer::with_aim(play_key, None, confidence, aim_key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_answer::MAX_REASON_LENGTH;
    use crate::bot::llm::llm_bot_properties::DEFAULT_JEV_URL;
    use crate::bot::llm::test_support::fixtures;
    use ac_sim::game::domain::bot::bot_brain::InputDecision;
    use ac_sim::game::domain::object::vector3::Vector3;
    use ac_sim::game::dto::Master;
    use serde_json::Value;

    fn client() -> JevProviderClient {
        JevProviderClient::new(DEFAULT_JEV_URL, "jev-latest")
    }

    fn json(body: &str) -> Value {
        serde_json::from_str(body).expect("valid JSON")
    }

    /// Field names in the order the body wrote them, read off the raw text since serde_json's
    /// own map sorts its keys.
    fn field_names(body: &str, path: &[&str]) -> Vec<String> {
        fixtures::ordered_field_names(body, path)
    }

    #[test]
    fn asks_one_choice_question_whose_options_are_complete_plays() {
        let body = client()
            .request_body(&fixtures::candidates(), "jev-latest")
            .expect("body");
        let tree = json(&body);

        assert_eq!(field_names(&body, &[]), ["model", "state", "questions"]);
        assert_eq!(tree["model"], "jev-latest");
        assert_eq!(field_names(&body, &["questions"]), ["play"]);
        assert_eq!(
            field_names(&body, &["questions", "play"]),
            ["type", "instructions", "criteria"]
        );
        let play = &tree["questions"]["play"];
        assert_eq!(play["type"], "choice");
        let instructions = play["instructions"].as_str().unwrap_or_default();
        assert!(instructions.contains("race between the two base hp values"));
        assert!(instructions.contains("hit the enemy base"));
        assert!(instructions.contains("never wait while enemy units are close"));
        assert_eq!(
            field_names(&body, &["questions", "play", "criteria"]),
            ["p0", "p1"]
        );
        assert!(
            play["criteria"]["p0"]
                .as_str()
                .unwrap_or_default()
                .starts_with("fire_shot (damage spell, cost 3")
        );
        assert_eq!(tree["state"]["ourHp"], 90);
        assert_eq!(tree["state"]["enemyHp"], 88);
        assert_eq!(tree["state"]["mana"], 5);
    }

    #[test]
    fn the_card_client_asks_with_the_card_instructions() {
        let cards =
            JevProviderClient::with_instructions(DEFAULT_JEV_URL, "jev-latest", CARD_INSTRUCTIONS);

        let body = cards
            .request_body(&fixtures::candidates(), "jev-latest")
            .expect("body");
        let instructions = json(&body)["questions"]["play"]["instructions"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        assert!(instructions.contains("You decide which card to play"));
        assert!(instructions.contains("a card we never play keeps blocking a slot"));
    }

    #[test]
    fn asks_where_each_summon_should_go_and_reads_the_chosen_cards_aim() {
        let cards = fixtures::card_builder_bundled().build(
            &fixtures::eye_with(vec![fixtures::FIRE_SHOT_ID, fixtures::SLIME_SUMMON_ID], 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        let body = client().request_body(&cards, "jev-latest").expect("body");

        assert_eq!(
            field_names(&body, &["questions"]),
            ["play", "aim_wind_slime_summon"]
        );
        assert!(
            json(&body)["questions"]["aim_wind_slime_summon"]["instructions"]
                .as_str()
                .unwrap_or_default()
                .starts_with("If wind_slime_summon is the card played")
        );
        let answer = client()
            .parse_response(
                r#"{"answers":{"play":{"choice":"wind_slime_summon","confidence":0.8},
                 "aim_wind_slime_summon":{"choice":"near_low"}}}"#,
            )
            .expect("answer");
        assert_eq!(answer.aim_key.as_deref(), Some("near_low"));
    }

    #[test]
    fn asks_one_stance_question_and_reads_its_choice() {
        let mut criteria = LlmJsonMap::new();
        criteria.put("attack", "Attack: a");
        criteria.put("defend", "Defend: d");
        let mut state = LlmJsonMap::new();
        state.put("mana", 5);

        let body = client()
            .stance_body(&criteria, &state, "jev-latest")
            .expect("body");

        assert_eq!(field_names(&body, &[]), ["model", "state", "questions"]);
        assert_eq!(field_names(&body, &["questions"]), ["stance"]);
        let stance = &json(&body)["questions"]["stance"];
        assert_eq!(stance["type"], "choice");
        assert!(
            stance["instructions"]
                .as_str()
                .unwrap_or_default()
                .contains("Code aims every cast")
        );
        assert_eq!(
            field_names(&body, &["questions", "stance", "criteria"]),
            ["attack", "defend"]
        );

        let answer = client()
            .parse_stance(
                r#"{"answers":{"stance":{"type":"choice","choice":"save","confidence":0.7}}}"#,
            )
            .expect("answer");
        assert_eq!(answer.play_key.as_deref(), Some("save"));
        assert_eq!(answer.confidence, Some(0.7));
        assert!(
            client()
                .parse_stance(r#"{"answers":{"play":{"choice":"p0"}}}"#)
                .is_err()
        );
    }

    #[test]
    fn a_realistic_body_stays_within_the_api_limits() {
        let rule = InputDecision {
            magic_id: fixtures::FIRE_SHOT_ID,
            target: Vector3::new(5.0, 0.0, 5.0),
            rule_id: "combo.mob-cluster".to_string(),
            reason: "AbstractExplosionMagic targets a cluster of 3 enemy mobs.".to_string(),
        };
        let candidates = fixtures::builder().build(
            &fixtures::eye_with(fixtures::full_hand(), 9),
            &fixtures::parameters(),
            Master::LeftPlayer,
            Some(&rule),
        );

        let body = client()
            .request_body(&candidates, "jev-latest")
            .expect("body");

        assert!(body.len() < 256_000);
        let criteria = &json(&body)["questions"]["play"]["criteria"];
        let size = criteria.as_object().map_or(0, serde_json::Map::len);
        assert!((2..=255).contains(&size));
        assert!(
            criteria["p0"]
                .as_str()
                .unwrap_or_default()
                .starts_with("STANDARD TACTIC")
        );
    }

    #[test]
    fn sends_the_bearer_key_as_json() {
        let headers = client().headers("sk-test");

        assert!(headers.contains(&("Authorization".to_string(), "Bearer sk-test".to_string())));
        assert!(headers.contains(&("Content-Type".to_string(), "application/json".to_string())));
    }

    #[test]
    fn maps_the_chosen_play_back_to_the_cast() {
        let answer = client()
            .parse_response(
                r#"{"model":"jev-latest","answers":{
                  "play":{"type":"choice","choice":"p1","probabilities":{"p0":0.18,"p1":0.82},"confidence":0.82}},
                 "usage":{}}
                "#,
            )
            .expect("answer");

        let decision = answer
            .to_decision(&fixtures::candidates(), client().rule_id())
            .expect("decision");

        assert_eq!(answer.play_key.as_deref(), Some("p1"));
        assert_eq!(answer.confidence, Some(0.82));
        assert_eq!(decision.magic_id, fixtures::FIRE_SHOT_ID);
        assert_eq!(decision.target, Vector3::new(3.5, 0.0, 4.0));
        assert_eq!(decision.rule_id, "llm.jev");
        assert!(decision.reason.starts_with(
            "(0.82) fire_shot (damage spell, cost 3, 20 damage in radius 1.5) at (3.5, 4)"
        ));
        assert!(decision.reason.chars().count() <= MAX_REASON_LENGTH);
    }

    #[test]
    fn wait_or_unknown_keys_cast_nothing() {
        let candidates = fixtures::candidates();
        let answer = |play: &str| {
            client()
                .parse_response(&format!(
                    r#"{{"answers":{{"play":{{"choice":"{play}"}}}}}}"#
                ))
                .expect("answer")
        };

        assert_eq!(answer("wait").to_decision(&candidates, "llm.jev"), None);
        assert_eq!(answer("p99").to_decision(&candidates, "llm.jev"), None);
        assert_eq!(answer("m3").to_decision(&candidates, "llm.jev"), None);
    }

    #[test]
    fn an_answer_without_a_play_choice_is_a_failure() {
        assert!(client().parse_response(r#"{"answers":{}}"#).is_err());
        assert!(
            client()
                .parse_response(r#"{"answers":{"magic":{"choice":"m3"}}}"#)
                .is_err()
        );
        assert!(client().parse_response("<html>").is_err());
    }
}
