//! Port of `J/bot/llm/OpenRouterProviderClient.java`.

use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use serde_json::Value;

use super::llm_answer::LlmAnswer;
use super::llm_call_failure::LlmCallFailure;
use super::llm_candidates::LlmCandidates;
use super::llm_json::{LlmJson, LlmJsonMap, read_tree};
use super::llm_provider_client::{LlmProviderClient, text};

pub const SYSTEM_PROMPT: &str = "You control a wizard in ArcaneCasters, a real-time lane battle on an 18 by 10 board. Each side \
has a base at one end; the match is won by bringing the enemy base hp to zero. Mana refills over \
time and every magic costs mana. Summons put units on the board that walk toward the enemy base; \
damage spells hit enemy units around the target point.
Every turn you get the board state and a list of plays. Each play is one magic and where it lands, \
described in words. Goal: win the lane battle. Defend first when enemy units are close to our base; \
prefer plays that kill units or are strong against the enemy units on the field; do not waste mana on \
a play that hits nothing. The STANDARD TACTIC play is what a solid rule bot would do. \"wait\" (when \
offered) casts nothing and saves mana; never wait while enemy units are close to our base.
Reply with a single JSON object and nothing else:
{\"play\": \"<play key, or wait>\", \"reason\": \"<at most 15 words>\"}";

/// OpenRouter chat completions: a system prompt that explains the game and the answer format,
/// and a user message with the state and the play options. The answer is read from
/// `choices[0].message.content`, code fences and stray text around the JSON tolerated.
#[derive(Debug, Clone)]
pub struct OpenRouterProviderClient {
    uri: String,
    default_model: String,
}

impl OpenRouterProviderClient {
    pub fn new(url: &str, default_model: &str) -> Self {
        Self {
            uri: url.to_string(),
            default_model: default_model.to_string(),
        }
    }
}

impl LlmProviderClient for OpenRouterProviderClient {
    fn r#type(&self) -> BotBrainType {
        BotBrainType::Openrouter
    }

    fn rule_id(&self) -> &'static str {
        "llm.openrouter"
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
            ("X-Title".to_string(), "ArcaneCasters".to_string()),
        ]
    }

    fn request_body(
        &self,
        candidates: &LlmCandidates,
        model: &str,
    ) -> Result<String, LlmCallFailure> {
        let unwritable = |error: serde_json::Error| {
            LlmCallFailure::new(format!("OpenRouter request could not be written: {error}"))
        };
        let user = format!(
            "State:\n{}\n\nPlays:\n{}",
            serde_json::to_string(candidates.state()).map_err(unwritable)?,
            serde_json::to_string(&candidates.criteria()).map_err(unwritable)?
        );
        let mut body = LlmJsonMap::new();
        body.put("model", model);
        body.put(
            "messages",
            vec![
                LlmJson::from(message("system", SYSTEM_PROMPT)),
                LlmJson::from(message("user", &user)),
            ],
        );
        let mut response_format = LlmJsonMap::new();
        response_format.put("type", "json_object");
        body.put("response_format", response_format);
        body.put("temperature", 0.3);
        body.put("max_tokens", 200);
        serde_json::to_string(&body).map_err(unwritable)
    }

    fn parse_response(&self, body: &str) -> Result<LlmAnswer, LlmCallFailure> {
        let tree =
            read_tree(body).ok_or_else(|| LlmCallFailure::new("OpenRouter answer is not JSON"))?;
        let content = text(
            tree.get("choices")
                .and_then(|choices| choices.get(0))
                .and_then(|choice| choice.get("message"))
                .and_then(|message| message.get("content")),
        )
        .filter(|content| !content.is_empty())
        .ok_or_else(|| LlmCallFailure::new("OpenRouter answer has no message content"))?;
        let answer = parse_content(&content)?;
        let play_key = first_text(&answer, &["play", "choice", "option"])
            .ok_or_else(|| LlmCallFailure::new("OpenRouter answer has no play key"))?;
        Ok(LlmAnswer::new(play_key, text(answer.get("reason")), None))
    }
}

fn message(role: &str, content: &str) -> LlmJsonMap {
    let mut message = LlmJsonMap::new();
    message.put("role", role);
    message.put("content", content);
    message
}

fn first_text(answer: &Value, fields: &[&str]) -> Option<String> {
    fields
        .iter()
        .filter_map(|field| text(answer.get(*field)))
        .find(|text| !text.is_empty())
}

/// The JSON object in the content, with any code fence or text around it ignored.
pub fn parse_content(content: &str) -> Result<Value, LlmCallFailure> {
    let (Some(start), Some(end)) = (content.find('{'), content.rfind('}')) else {
        return Err(LlmCallFailure::new(
            "OpenRouter content holds no JSON object",
        ));
    };
    if end <= start {
        return Err(LlmCallFailure::new(
            "OpenRouter content holds no JSON object",
        ));
    }
    let node = read_tree(&content[start..=end])
        .ok_or_else(|| LlmCallFailure::new("OpenRouter content is not valid JSON"))?;
    if !node.is_object() {
        return Err(LlmCallFailure::new(
            "OpenRouter content is not a JSON object",
        ));
    }
    Ok(node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_answer::MAX_REASON_LENGTH;
    use crate::bot::llm::llm_bot_properties::DEFAULT_OPENROUTER_URL;
    use crate::bot::llm::test_support::fixtures;
    use ac_sim::game::domain::object::vector3::Vector3;

    fn client() -> OpenRouterProviderClient {
        OpenRouterProviderClient::new(DEFAULT_OPENROUTER_URL, "openrouter/auto")
    }

    fn response(escaped_content: &str) -> String {
        format!(
            r#"{{"id":"gen-1","choices":[{{"message":{{"role":"assistant","content":"{escaped_content}"}}}}]}}"#
        )
    }

    #[test]
    fn writes_the_documented_chat_completion_body_with_the_plays() {
        let body: Value = serde_json::from_str(
            &client()
                .request_body(&fixtures::candidates(), "openrouter/auto")
                .expect("body"),
        )
        .expect("valid JSON");

        assert_eq!(body["model"], "openrouter/auto");
        assert_eq!(body["response_format"]["type"], "json_object");
        assert_eq!(body["temperature"], 0.3);
        assert_eq!(body["max_tokens"], 200);
        assert_eq!(body["messages"].as_array().map(Vec::len), Some(2));
        assert_eq!(body["messages"][0]["role"], "system");
        let system = body["messages"][0]["content"].as_str().unwrap_or_default();
        assert!(system.contains("{\"play\": \"<play key, or wait>\", \"reason\""));
        assert!(system.contains("STANDARD TACTIC"));
        assert_eq!(body["messages"][1]["role"], "user");
        let user = body["messages"][1]["content"].as_str().unwrap_or_default();
        for expected in [
            "\"mana\":5",
            "\"ourHp\":90",
            "Plays:",
            "\"p0\":\"fire_shot (damage spell, cost 3",
            "\"p1\":\"fire_shot",
        ] {
            assert!(user.contains(expected), "{expected} in {user}");
        }
    }

    #[test]
    fn sends_the_title_header() {
        let headers = client().headers("sk-or");

        assert!(headers.contains(&("Authorization".to_string(), "Bearer sk-or".to_string())));
        assert!(headers.contains(&("X-Title".to_string(), "ArcaneCasters".to_string())));
    }

    #[test]
    fn reads_the_play_from_the_message_content() {
        let answer = client()
            .parse_response(&response(
                r#"{\"play\":\"p1\",\"reason\":\"Burn the slime before it reaches my base\"}"#,
            ))
            .expect("answer");

        let decision = answer
            .to_decision(&fixtures::candidates(), client().rule_id())
            .expect("decision");

        assert_eq!(decision.magic_id, fixtures::FIRE_SHOT_ID);
        assert_eq!(decision.target, Vector3::new(3.5, 0.0, 4.0));
        assert_eq!(decision.rule_id, "llm.openrouter");
        assert_eq!(decision.reason, "Burn the slime before it reaches my base");
    }

    #[test]
    fn tolerates_code_fences_and_another_key_name() {
        let waiting = client()
            .parse_response(&response(
                r#"```json\n{\"play\": \"wait\", \"reason\": \"saving\"}\n```"#,
            ))
            .expect("answer");
        assert_eq!(waiting.play_key.as_deref(), Some("wait"));
        assert_eq!(
            waiting.to_decision(&fixtures::candidates(), client().rule_id()),
            None
        );

        let choice = client()
            .parse_response(&response(r#"Sure: {\"choice\": \"p0\"}"#))
            .expect("answer");
        assert_eq!(
            choice
                .to_decision(&fixtures::candidates(), client().rule_id())
                .map(|decision| decision.target),
            Some(Vector3::new(6.0, 0.0, 6.0))
        );
    }

    #[test]
    fn without_a_reason_the_thought_is_the_play_description() {
        let answer = client()
            .parse_response(&response(r#"{\"play\":\"p0\"}"#))
            .expect("answer");

        let reason = answer
            .to_decision(&fixtures::candidates(), client().rule_id())
            .expect("decision")
            .reason;

        assert!(reason.starts_with("fire_shot (damage spell"));
        assert_eq!(reason.chars().count(), MAX_REASON_LENGTH);
    }

    #[test]
    fn truncates_a_long_reason() {
        let reason = "x".repeat(300);
        let answer = client()
            .parse_response(&response(&format!(
                r#"{{\"play\":\"p0\",\"reason\":\"{reason}\"}}"#
            )))
            .expect("answer");

        assert_eq!(
            answer
                .to_decision(&fixtures::candidates(), client().rule_id())
                .map(|decision| decision.reason.chars().count()),
            Some(MAX_REASON_LENGTH)
        );
    }

    #[test]
    fn unknown_keys_cast_nothing() {
        let answer = client()
            .parse_response(&response(r#"{\"play\":\"p999\"}"#))
            .expect("answer");

        assert_eq!(
            answer.to_decision(&fixtures::candidates(), client().rule_id()),
            None
        );
    }

    #[test]
    fn content_without_a_play_is_a_failure() {
        assert!(
            client()
                .parse_response(&response("I would cast fire shot."))
                .is_err()
        );
        assert!(
            client()
                .parse_response(&response(r#"{\"reason\":\"hmm\"}"#))
                .is_err()
        );
        assert!(client().parse_response(r#"{"choices":[]}"#).is_err());
    }
}
