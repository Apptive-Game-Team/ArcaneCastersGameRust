use sqlx::{PgExecutor, Row};
use tracing::warn;

use crate::error::DataResult;

/// Java `MagicInfoDto`; `element` is the `ElementType` constant name (`NONE`, `FIRE`, `WATER`,
/// `NATURE`, `LIGHTNING`, `ROCK`, `WIND`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicInfo {
    pub id: i64,
    pub name: String,
    pub element: String,
}

const KNOWN_ELEMENTS: [&str; 7] = [
    "NONE",
    "FIRE",
    "WATER",
    "NATURE",
    "LIGHTNING",
    "ROCK",
    "WIND",
];

pub async fn exist_user_magic<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    magic_id: i64,
) -> DataResult<bool> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM user_magics WHERE user_id = $1 AND magic_id = $2)",
    )
    .bind(user_id)
    .bind(magic_id)
    .fetch_one(db)
    .await?;
    Ok(exists)
}

pub async fn get_all_magic<'e>(db: impl PgExecutor<'e>) -> DataResult<Vec<MagicInfo>> {
    let rows = sqlx::query("SELECT id, name, element FROM magics")
        .fetch_all(db)
        .await?;
    let mut magics = Vec::with_capacity(rows.len());
    for row in rows {
        let name: String = row.try_get("name")?;
        let element: Option<String> = row.try_get("element")?;
        magics.push(MagicInfo {
            id: row.try_get("id")?,
            element: to_element(&name, element.as_deref()),
            name,
        });
    }
    Ok(magics)
}

// magics.element is a varchar with a check constraint, not an enum, so a value the server does
// not know is a data problem rather than a reason to refuse to load the whole catalogue.
pub fn to_element(magic_name: &str, element: Option<&str>) -> String {
    let Some(element) = element.filter(|value| !value.trim().is_empty()) else {
        return "NONE".to_string();
    };
    let upper = element.to_uppercase();
    if KNOWN_ELEMENTS.contains(&upper.as_str()) {
        upper
    } else {
        warn!(
            "[Magic:UnknownElement] magic ({}) has element '{}'; treating it as NONE",
            magic_name, element
        );
        "NONE".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_elements() {
        assert_eq!(to_element("a", Some("Fire")), "FIRE");
        assert_eq!(to_element("a", Some("None")), "NONE");
        assert_eq!(to_element("a", Some("  ")), "NONE");
        assert_eq!(to_element("a", None), "NONE");
        assert_eq!(to_element("a", Some("Plasma")), "NONE");
    }
}
