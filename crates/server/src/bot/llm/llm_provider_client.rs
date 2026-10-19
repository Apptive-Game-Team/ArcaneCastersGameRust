//! Port of `J/bot/llm/LlmProviderClient.java`.

use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use serde_json::Value;

use super::llm_answer::LlmAnswer;
use super::llm_call_failure::LlmCallFailure;
use super::llm_candidates::LlmCandidates;
use super::llm_json::read_tree;

/// How one provider's request is written and its answer read. Pure: no network, no state.
pub trait LlmProviderClient: Send + Sync {
    fn r#type(&self) -> BotBrainType;

    /// The ruleId the bot-thought DTO shows for this provider's casts.
    fn rule_id(&self) -> &'static str;

    fn uri(&self) -> &str;

    fn default_model(&self) -> &str;

    /// Header name and value pairs. The only place the API key goes.
    fn headers(&self, api_key: &str) -> Vec<(String, String)>;

    fn request_body(
        &self,
        candidates: &LlmCandidates,
        model: &str,
    ) -> Result<String, LlmCallFailure>;

    fn parse_response(&self, body: &str) -> Result<LlmAnswer, LlmCallFailure>;
}

/// The provider's error message from a non-2xx body, if it has the usual shape; never the
/// request.
pub fn error_message(body: &str) -> Option<String> {
    // Not JSON: the status alone has to do.
    let tree = read_tree(body)?;
    let message = tree.get("error")?.get("message")?.as_str()?;
    Some(message.chars().take(200).collect())
}

/// The trimmed text of a JSON string node, or `None` for a missing or non-text node.
pub fn text(node: Option<&Value>) -> Option<String> {
    node.and_then(Value::as_str)
        .map(|text| super::llm_bot_properties::java_trim(text).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_usual_error_shape_only() {
        assert_eq!(
            error_message(r#"{"error":{"code":500,"message":"upstream"}}"#).as_deref(),
            Some("upstream")
        );
        assert_eq!(error_message("<html>"), None);
        assert_eq!(error_message(r#"{"error":"flat"}"#), None);
        assert_eq!(
            error_message(&format!(
                r#"{{"error":{{"message":"{}"}}}}"#,
                "m".repeat(300)
            ))
            .map(|message| message.len()),
            Some(200)
        );
    }
}
