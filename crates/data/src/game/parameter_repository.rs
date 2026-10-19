use std::collections::BTreeMap;

use sqlx::{PgExecutor, Row};
use tracing::debug;

use crate::error::DataResult;

/// One query gives an internally consistent input set for an offline replay generation.
/// Keys are `lower(object name) + "." + parameter name`.
pub async fn snapshot<'e>(db: impl PgExecutor<'e>) -> DataResult<BTreeMap<String, f64>> {
    let rows = sqlx::query(
        "SELECT game_objects.name AS object_name, parameters.name AS parameter_name, value \
         FROM parameter_values \
         JOIN game_objects ON parameter_values.game_object_id = game_objects.id \
         JOIN parameters ON parameter_values.parameter_id = parameters.id",
    )
    .fetch_all(db)
    .await?;
    let mut values = BTreeMap::new();
    for row in rows {
        let object_name: String = row.try_get("object_name")?;
        let parameter_name: String = row.try_get("parameter_name")?;
        // JDBC getDouble reads a NULL as 0.0.
        let value: f64 = row.try_get::<Option<f64>, _>("value")?.unwrap_or(0.0);
        values.insert(
            format!("{}.{}", object_name.to_lowercase(), parameter_name),
            value,
        );
    }
    Ok(values)
}

/// The object name is lower-cased before it reaches the query, as in Java.
pub async fn get_parameter_value<'e>(
    db: impl PgExecutor<'e>,
    game_object: &str,
    parameter: &str,
) -> DataResult<Option<f64>> {
    debug!(
        "[Database] get parameter gameobject: {} | parameter: {}",
        game_object, parameter
    );
    let row = sqlx::query(
        "SELECT value \
         FROM parameter_values \
         JOIN game_objects ON parameter_values.game_object_id = game_objects.id \
         JOIN parameters ON parameter_values.parameter_id = parameters.id \
         WHERE game_objects.name = $1 AND parameters.name = $2",
    )
    .bind(game_object.to_lowercase())
    .bind(parameter)
    .fetch_optional(db)
    .await?;
    // A NULL value column reads as no value, like Java's Optional of a null Double.
    Ok(match row {
        Some(row) => row.try_get::<Option<f64>, _>("value")?,
        None => None,
    })
}
