use sqlx::{PgExecutor, Row, postgres::PgRow};

use crate::error::DataResult;

/// Java `CardsDto`: a magic and how many copies of it are in a deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardsDto {
    pub id: i64,
    pub name: String,
    pub count: i32,
}

fn map(row: &PgRow) -> Result<CardsDto, sqlx::Error> {
    Ok(CardsDto {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        count: row.try_get("count")?,
    })
}

// deck_cards keeps its table name and points at magics instead of cards.
pub async fn get_selected_deck<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
) -> DataResult<Vec<CardsDto>> {
    let rows = sqlx::query(
        "SELECT magics.id AS id, magics.name AS name, deck_cards.count AS count \
         FROM users \
         JOIN decks ON decks.id = users.selected_deck_id \
         JOIN deck_cards ON deck_cards.deck_id = decks.id \
         JOIN magics ON magics.id = deck_cards.magic_id \
         WHERE users.id = $1 AND magics.purpose = 'PLAYER'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(map).collect::<Result<_, _>>()?)
}

pub async fn get_deck<'e>(db: impl PgExecutor<'e>, deck_id: i64) -> DataResult<Vec<CardsDto>> {
    let rows = sqlx::query(
        "SELECT magics.id AS id, magics.name AS name, deck_cards.count AS count \
         FROM decks \
         JOIN deck_cards ON deck_cards.deck_id = decks.id \
         JOIN magics ON magics.id = deck_cards.magic_id \
         WHERE decks.id = $1 AND magics.purpose = 'PLAYER'",
    )
    .bind(deck_id)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(map).collect::<Result<_, _>>()?)
}

pub async fn get_selected_deck_id<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
) -> DataResult<Option<i64>> {
    crate::auth::user_repository::get_selected_deck_id(db, user_id).await
}

/// Each magic counts once (`1 AS count`).
pub async fn get_magics<'e>(
    db: impl PgExecutor<'e>,
    magic_ids: &[i64],
) -> DataResult<Vec<CardsDto>> {
    if magic_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        "SELECT id, name, 1 AS count FROM magics WHERE id = ANY($1) AND purpose = 'PLAYER'",
    )
    .bind(magic_ids)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(map).collect::<Result<_, _>>()?)
}
