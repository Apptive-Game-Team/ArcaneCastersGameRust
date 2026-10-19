//! Port of `J/bot/llm/LlmAnswer.java`.

use ac_sim::game::domain::bot::bot_brain::InputDecision;

use super::llm_candidates::{LlmCandidates, WAIT};

/// Longest reason the bot-thought DTO is given.
pub const MAX_REASON_LENGTH: usize = 120;

/// The play key a provider picked. Mapped back to a cast only through [`LlmCandidates`], so an
/// unknown key or a `wait` never turns into a cast.
///
/// `reason` is the model's own short reason, or `None` (jev gives none); `confidence` the
/// provider's confidence in the choice, or `None`; `aim_key` where the chosen card should land,
/// from the play's aims, or `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmAnswer {
    pub play_key: Option<String>,
    pub reason: Option<String>,
    pub confidence: Option<f64>,
    pub aim_key: Option<String>,
}

impl LlmAnswer {
    pub fn new(
        play_key: impl Into<String>,
        reason: Option<String>,
        confidence: Option<f64>,
    ) -> Self {
        Self::with_aim(play_key, reason, confidence, None)
    }

    pub fn with_aim(
        play_key: impl Into<String>,
        reason: Option<String>,
        confidence: Option<f64>,
        aim_key: Option<String>,
    ) -> Self {
        Self {
            play_key: Some(play_key.into()),
            reason,
            confidence,
            aim_key,
        }
    }

    /// The cast this answer names, or `None` when it names none or names a play that was not
    /// offered.
    pub fn to_decision(&self, candidates: &LlmCandidates, rule_id: &str) -> Option<InputDecision> {
        let play_key = self.play_key.as_deref()?;
        if play_key == WAIT {
            return None;
        }
        let play = candidates.play(play_key)?;
        let text = match self
            .reason
            .as_deref()
            .filter(|reason| !reason.trim().is_empty())
        {
            Some(reason) => reason.trim().to_string(),
            None => {
                let confidence = self
                    .confidence
                    .map(|confidence| format!("({}) ", format_fixed(confidence, 2)))
                    .unwrap_or_default();
                format!("{confidence}{}", play.description)
            }
        };
        Some(InputDecision {
            magic_id: play.magic_id,
            target: play.target_for(self.aim_key.as_deref()),
            rule_id: rule_id.to_string(),
            reason: truncate(&text),
        })
    }
}

/// `String.format(Locale.ROOT, "%.<places>f", value)`: Java rounds the shortest decimal that
/// reads back as the double half up (2.675 prints 2.68, where C prints 2.67).
pub(crate) fn format_fixed(value: f64, places: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN".to_string()
        } else if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    // Java formats the shortest decimal that reads back as the double (Double.toString's digits)
    // and rounds that half up; Rust's `{}` prints the same shortest digits.
    let shortest = format!("{value}");
    round_decimal_half_up(&shortest, places)
}

/// Rounds a plain decimal string (`-12.345`) half up to `places` digits after the point.
fn round_decimal_half_up(decimal: &str, places: usize) -> String {
    let (negative, digits) = match decimal.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, decimal),
    };
    let (integer, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let mut kept: Vec<u8> = integer.bytes().map(|digit| digit - b'0').collect();
    let fraction: Vec<u8> = fraction.bytes().map(|digit| digit - b'0').collect();
    for index in 0..places {
        kept.push(fraction.get(index).copied().unwrap_or(0));
    }
    if fraction.get(places).is_some_and(|&digit| digit >= 5) {
        let mut index = kept.len();
        loop {
            if index == 0 {
                kept.insert(0, 1);
                break;
            }
            index -= 1;
            if kept[index] == 9 {
                kept[index] = 0;
            } else {
                kept[index] += 1;
                break;
            }
        }
    }
    let split = kept.len() - places;
    let integer: String = kept[..split]
        .iter()
        .map(|digit| (b'0' + digit) as char)
        .collect();
    let fraction: String = kept[split..]
        .iter()
        .map(|digit| (b'0' + digit) as char)
        .collect();
    // Java keeps the sign of a negative value that rounds to zero: -0.001 prints -0.00.
    let sign = if negative { "-" } else { "" };
    if places == 0 {
        format!("{sign}{integer}")
    } else {
        format!("{sign}{integer}.{fraction}")
    }
}

/// Collapses whitespace runs to one space and cuts the text to [`MAX_REASON_LENGTH`].
pub fn truncate(text: &str) -> String {
    let single_line = collapse_whitespace(text);
    if single_line.chars().count() <= MAX_REASON_LENGTH {
        single_line
    } else {
        single_line.chars().take(MAX_REASON_LENGTH).collect()
    }
}

/// `text.replaceAll("\\s+", " ")`, where Java's `\s` is `[ \t\n\x0B\f\r]`.
pub(crate) fn collapse_whitespace(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut in_run = false;
    for character in text.chars() {
        if matches!(character, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r') {
            if !in_run {
                collapsed.push(' ');
            }
            in_run = true;
        } else {
            collapsed.push(character);
            in_run = false;
        }
    }
    collapsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_the_confidence_as_java_does() {
        assert_eq!(format_fixed(0.82, 2), "0.82");
        assert_eq!(format_fixed(0.9, 2), "0.90");
        assert_eq!(format_fixed(0.125, 2), "0.13");
        assert_eq!(format_fixed(0.995, 2), "1.00");
        assert_eq!(format_fixed(1.0, 2), "1.00");
        assert_eq!(format_fixed(-0.001, 2), "-0.00");
        assert_eq!(format_fixed(0.135, 2), "0.14");
        assert_eq!(format_fixed(2.675, 2), "2.68");
        assert_eq!(format_fixed(0.05, 1), "0.1");
        assert_eq!(format_fixed(11.65, 1), "11.7");
    }

    #[test]
    fn collapses_whitespace_and_cuts_long_text() {
        assert_eq!(truncate("a \n\t b"), "a b");
        assert_eq!(truncate(&"x".repeat(300)).len(), MAX_REASON_LENGTH);
    }
}
