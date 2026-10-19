//! Configuration (`application.yml`) and the request logging filter.

pub mod application_properties;
pub mod property_source;
pub mod request_logging_filter;

pub use application_properties::AppConfig;

/// Trims surrounding whitespace and every trailing `/`, as the Java property records do.
pub fn strip_trailing_slashes(value: &str) -> String {
    value.trim().trim_end_matches('/').to_string()
}
