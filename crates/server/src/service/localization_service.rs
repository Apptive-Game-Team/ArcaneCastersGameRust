//! Localized messages, after `LocalizationService` and `LocalizationConfig`.
//!
//! Java resolves the locale from `Accept-Language` with Korean as the default, and reads
//! `messages_<locale>.properties` with the code itself as the fallback text. Outside an HTTP
//! request (a STOMP frame, a scheduler) the locale is Korean.

use std::collections::HashMap;
use std::sync::OnceLock;

use axum::extract::FromRequestParts;
use axum::http::header::ACCEPT_LANGUAGE;
use axum::http::request::Parts;

use crate::config::property_source::parse_properties;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Locale {
    #[default]
    Korean,
    English,
}

impl Locale {
    /// `AcceptHeaderLocaleResolver` with Korean as the default. A language with no bundle
    /// falls back to the JVM's system locale in Java, which is English in the server image.
    pub fn from_accept_language(header: Option<&str>) -> Locale {
        let Some(first) = header
            .and_then(|value| value.split(',').next())
            .map(|tag| {
                tag.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .filter(|tag| !tag.is_empty() && tag != "*")
        else {
            return Locale::Korean;
        };
        if first == "ko" || first.starts_with("ko-") || first.starts_with("ko_") {
            Locale::Korean
        } else {
            Locale::English
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Locale {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok());
        Ok(Locale::from_accept_language(header))
    }
}

fn bundle(locale: Locale) -> &'static HashMap<String, String> {
    static KOREAN: OnceLock<HashMap<String, String>> = OnceLock::new();
    static ENGLISH: OnceLock<HashMap<String, String>> = OnceLock::new();
    match locale {
        Locale::Korean => KOREAN.get_or_init(|| {
            parse_properties(include_str!("../../resources/messages_ko.properties"))
        }),
        Locale::English => ENGLISH.get_or_init(|| {
            parse_properties(include_str!("../../resources/messages_en.properties"))
        }),
    }
}

pub fn get_message(code: &str, locale: Locale) -> String {
    get_message_with_args(code, &[], locale)
}

/// Replaces `{0}`, `{1}`, ... with `args`, as `MessageFormat` does for these bundles.
pub fn get_message_with_args(code: &str, args: &[&str], locale: Locale) -> String {
    let mut message = bundle(locale)
        .get(code)
        .cloned()
        .unwrap_or_else(|| code.to_string());
    for (index, arg) in args.iter().enumerate() {
        message = message.replace(&format!("{{{index}}}"), arg);
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_locale_like_spring() {
        assert_eq!(Locale::from_accept_language(None), Locale::Korean);
        assert_eq!(
            Locale::from_accept_language(Some("en-US,en;q=0.9")),
            Locale::English
        );
        assert_eq!(Locale::from_accept_language(Some("ko-KR")), Locale::Korean);
    }

    #[test]
    fn reads_bundles_and_falls_back_to_the_code() {
        assert_eq!(
            get_message("error.unauthorized", Locale::English),
            "Unauthorized."
        );
        assert_eq!(
            get_message("error.unauthorized", Locale::Korean),
            "인증되지 않았습니다."
        );
        assert_eq!(get_message("no.such.code", Locale::English), "no.such.code");
        assert_eq!(
            get_message_with_args("error.user.not.found", &["7"], Locale::English),
            "User not found: 7"
        );
    }
}
