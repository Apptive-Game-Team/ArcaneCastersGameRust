//! Port of `J/bot/llm/MagicDescriptions.java`.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use tracing::warn;

pub const RESOURCE: &str = "bot/magic-descriptions.properties";

/// `src/main/resources/bot/magic-descriptions.properties` of the Java server, compiled in.
const BUNDLED_TEXT: &str = include_str!("../../../resources/bot/magic-descriptions.properties");

/// The card text a player reads for each magic, keyed by magic name: what the magic does, in
/// words.
///
/// The database carries no description, so `bot/magic-descriptions.properties` holds a copy of
/// the client's English magic book (MagicBook_en). A magic with no line reads as `None`.
#[derive(Debug, Clone, Default)]
pub struct MagicDescriptions {
    by_name: HashMap<String, String>,
}

impl MagicDescriptions {
    pub fn new(by_name: HashMap<String, String>) -> Self {
        Self { by_name }
    }

    pub fn bundled() -> Arc<MagicDescriptions> {
        static BUNDLED: OnceLock<Arc<MagicDescriptions>> = OnceLock::new();
        BUNDLED.get_or_init(|| Arc::new(load())).clone()
    }

    pub fn describe(&self, magic_name: &str) -> Option<&str> {
        self.by_name.get(magic_name).map(String::as_str)
    }
}

fn load() -> MagicDescriptions {
    match parse_properties(BUNDLED_TEXT) {
        Ok(entries) => MagicDescriptions::new(entries.into_iter().collect()),
        Err(problem) => {
            warn!(
                "[LlmBot] {} could not be read; magics are offered without their card text: {}",
                RESOURCE, problem
            );
            MagicDescriptions::default()
        }
    }
}

/// `java.util.Properties.load(Reader)`: `#` and `!` comment lines, `=`, `:` or whitespace
/// between key and value, backslash escapes (`\t`, `\n`, `\r`, `\f`, `\uXXXX`, and `\c` for any
/// other `c`), and lines continued by an odd number of trailing backslashes. A repeated key keeps
/// its last value. A malformed `\u` escape fails the whole load, as Java throws.
pub fn parse_properties(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for logical in logical_lines(text) {
        let (key, value) = split_key_value(&logical);
        let key = unescape(key)?;
        let value = unescape(value)?;
        match entries.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = value,
            None => entries.push((key, value)),
        }
    }
    Ok(entries)
}

fn is_properties_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\u{0C}')
}

/// The logical lines: comments and blank lines dropped, continuations joined with the leading
/// whitespace of each continuation line removed. Escapes are still in place.
fn logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current: Option<String> = None;
    for natural in text.split('\n') {
        let natural = natural.strip_suffix('\r').unwrap_or(natural);
        // A lone '\r' also ends a natural line.
        for natural in natural.split('\r') {
            let stripped = natural.trim_start_matches(is_properties_whitespace);
            let continuing = current.is_some();
            if !continuing && (stripped.is_empty() || stripped.starts_with(['#', '!'])) {
                continue;
            }
            let trailing_backslashes = stripped.chars().rev().take_while(|&c| c == '\\').count();
            let continues = trailing_backslashes % 2 == 1;
            let body = if continues {
                &stripped[..stripped.len() - 1]
            } else {
                stripped
            };
            let mut line = current.take().unwrap_or_default();
            line.push_str(body);
            if continues {
                current = Some(line);
            } else {
                lines.push(line);
            }
        }
    }
    if let Some(line) = current {
        lines.push(line);
    }
    lines
}

/// The raw key and value of one logical line: the key ends at the first unescaped `=`, `:` or
/// whitespace; whitespace and one `=` or `:` after it are skipped.
fn split_key_value(line: &str) -> (&str, &str) {
    let mut escaped = false;
    let mut key_end = line.len();
    for (index, character) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if character == '=' || character == ':' || is_properties_whitespace(character) {
            key_end = index;
            break;
        }
    }
    let key = &line[..key_end];
    let mut rest = line[key_end..].trim_start_matches(is_properties_whitespace);
    if let Some(after) = rest.strip_prefix(['=', ':']) {
        rest = after.trim_start_matches(is_properties_whitespace);
    }
    (key, rest)
}

fn unescape(raw: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\u{0C}'),
            Some('u') => {
                let hex: String = characters.by_ref().take(4).collect();
                let unit = (hex.len() == 4)
                    .then(|| u16::from_str_radix(&hex, 16).ok())
                    .flatten()
                    .ok_or_else(|| "Malformed \\uxxxx encoding.".to_string())?;
                push_utf16_unit(&mut out, unit, &mut characters)?;
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    Ok(out)
}

/// Appends one UTF-16 code unit from a `\u` escape, joining a surrogate pair written as two
/// escapes. A lone surrogate, which Java would keep, becomes U+FFFD.
fn push_utf16_unit(
    out: &mut String,
    unit: u16,
    characters: &mut std::str::Chars<'_>,
) -> Result<(), String> {
    if (0xD800..0xDC00).contains(&unit) {
        let lookahead = characters.clone().take(6).collect::<String>();
        if let Some(low) = lookahead
            .strip_prefix("\\u")
            .and_then(|hex| u16::from_str_radix(hex, 16).ok())
            .filter(|low| (0xDC00..0xE000).contains(low))
        {
            for _ in 0..6 {
                characters.next();
            }
            out.extend(char::decode_utf16([unit, low]).map(|c| c.unwrap_or('\u{FFFD}')));
            return Ok(());
        }
    }
    out.extend(char::decode_utf16([unit]).map(|c| c.unwrap_or('\u{FFFD}')));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_card_text_covers_the_magic_book() {
        let bundled = MagicDescriptions::bundled();
        assert!(bundled.describe("wind_totem").is_some_and(|text| {
            text.starts_with("Places a wind totem that repeatedly pushes enemy ground units")
        }));
        assert_eq!(bundled.describe("no_such_magic"), None);
        assert!(bundled.describe("aqua_archer").is_some());
    }

    #[test]
    fn reads_properties_as_java_does() {
        let text = "# comment\n! also a comment\n\n  key1 = value one\nkey2:value two\nkey3 value three\n\
                    long = first \\\n      second\\\\\nescaped\\ key=tab\\there \\u00e9\\uD83D\\uDE00\r\n\
                    key1=replaced\nempty\n";

        let entries = parse_properties(text).expect("parses");

        assert_eq!(
            entries,
            [
                ("key1".to_string(), "replaced".to_string()),
                ("key2".to_string(), "value two".to_string()),
                ("key3".to_string(), "value three".to_string()),
                ("long".to_string(), "first second\\".to_string()),
                ("escaped key".to_string(), "tab\there é😀".to_string()),
                ("empty".to_string(), String::new()),
            ]
        );
    }

    #[test]
    fn a_malformed_unicode_escape_fails_the_load() {
        assert!(parse_properties("key=\\u12").is_err());
    }
}
