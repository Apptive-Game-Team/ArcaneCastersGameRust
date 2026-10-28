use std::collections::{BTreeMap, BTreeSet};

use crate::auth::user_repository;
use crate::bot::{bot_persona::BotPersona, bot_persona_repository};
use crate::deck::deck_repository;
use sqlx::{PgConnection, PgPool, Row};

use super::{magic_repository, parameter_repository, pve_scenario_repository};
use crate::error::{DataError, DataResult};

#[derive(Debug, Clone)]
pub struct BattleContentSnapshot {
    pub pve: Option<(i64, pve_scenario_repository::PveScenario)>,
    pub scenario_map: Option<String>,
    pub profiles: [ParticipantSnapshot; 2],
    pub parameters: BTreeMap<String, i64>,
    pub magics: Vec<magic_repository::MagicInfo>,
    pub left_owned_magic_ids: Vec<i64>,
    pub right_owned_magic_ids: Vec<i64>,
    pub magic_tags: BTreeMap<i64, BTreeSet<String>>,
    pub object_tags: BTreeMap<String, BTreeSet<String>>,
    pub counter_rules: BTreeMap<(String, String), i64>,
}

#[derive(Debug, Clone)]
pub struct ParticipantSnapshot {
    pub user_id: i64,
    pub selected_deck: Vec<i64>,
    pub novice_progress_raw: i64,
    pub persona: Option<PersonaSnapshot>,
}

#[derive(Debug, Clone)]
pub struct PersonaSnapshot {
    pub persona: BotPersona,
    pub counter_aggression_raw: i64,
}

async fn participant(
    db: &mut PgConnection,
    id: i64,
    deck: Option<&[i64]>,
) -> DataResult<ParticipantSnapshot> {
    let selected_deck = if let Some(deck) = deck {
        deck.to_vec()
    } else {
        deck_repository::get_selected_deck(&mut *db, id)
            .await?
            .into_iter()
            .flat_map(|cards| std::iter::repeat_n(cards.id, cards.count.max(0) as usize))
            .collect()
    };
    let novice_progress_raw = fixed_raw(user_repository::novice_progress(&mut *db, id).await?)?;
    let persona = if id < 0 {
        let persona = bot_persona_repository::find_by_user_id(&mut *db, id)
            .await?
            .unwrap_or_else(BotPersona::default_persona);
        Some(PersonaSnapshot {
            counter_aggression_raw: fixed_raw(persona.counter_aggression)?,
            persona,
        })
    } else {
        None
    };
    Ok(ParticipantSnapshot {
        user_id: id,
        selected_deck,
        novice_progress_raw,
        persona,
    })
}

// DB의 기존 float8은 이 경계에서만 변환한다. 참가자는 변환된 동일 정수로 시작한다.
pub fn fixed_raw(value: f64) -> DataResult<i64> {
    let scaled = value * 4_294_967_296.0;
    if !scaled.is_finite()
        || !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&scaled)
    {
        return Err(DataError::InvalidArgument(
            "Value is outside Q32.32 range.".into(),
        ));
    }
    Ok(scaled.trunc() as i64)
}

pub async fn load(pool: &PgPool, left: i64, right: i64) -> DataResult<BattleContentSnapshot> {
    load_with_decks(pool, left, right, None, None).await
}

pub async fn load_with_decks(
    pool: &PgPool,
    left: i64,
    right: i64,
    left_deck: Option<&[i64]>,
    right_deck: Option<&[i64]>,
) -> DataResult<BattleContentSnapshot> {
    load_with_scenario(pool, left, right, left_deck, right_deck, None).await
}

pub async fn load_with_scenario(
    pool: &PgPool,
    left: i64,
    right: i64,
    left_deck: Option<&[i64]>,
    right_deck: Option<&[i64]>,
    scenario_id: Option<i64>,
) -> DataResult<BattleContentSnapshot> {
    if [left_deck, right_deck]
        .into_iter()
        .flatten()
        .any(|deck| deck.len() != 15)
    {
        return Err(DataError::InvalidArgument(
            "Invalid matchmaking deck snapshot.".into(),
        ));
    }
    if left == right {
        return Err(DataError::InvalidArgument(
            "Participants must be distinct.".into(),
        ));
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let mut profiles = [
        participant(&mut tx, left, left_deck).await?,
        participant(&mut tx, right, right_deck).await?,
    ];
    let parameters = parameter_repository::snapshot(&mut *tx)
        .await?
        .into_iter()
        .map(|(key, value)| fixed_raw(value).map(|raw| (key, raw)))
        .collect::<DataResult<BTreeMap<_, _>>>()?;
    let mut magics = magic_repository::get_all_magic(&mut *tx).await?;
    magics.sort_by_key(|magic| magic.id);
    // lobby가 매칭 시 확정한 덱을 우선한다. 기존 DeckService처럼 장수와 마법 존재만 검사한다.
    for (profile, deck) in profiles.iter_mut().zip([left_deck, right_deck]) {
        if let Some(deck) = deck {
            if deck.len() != 15
                || deck
                    .iter()
                    .any(|id| magics.binary_search_by_key(id, |magic| magic.id).is_err())
            {
                return Err(DataError::InvalidArgument(
                    "Invalid matchmaking deck snapshot.".into(),
                ));
            }
            profile.selected_deck = deck.to_vec();
        }
    }
    let owned = sqlx::query("SELECT user_id, magic_id FROM user_magics WHERE user_id = ANY($1) ORDER BY user_id, magic_id")
        .bind(vec![left, right]).fetch_all(&mut *tx).await?;
    let mut left_owned = BTreeSet::new();
    let mut right_owned = BTreeSet::new();
    for row in owned {
        let user: i64 = row.try_get("user_id")?;
        let magic: i64 = row.try_get("magic_id")?;
        if user == left {
            left_owned.insert(magic);
        } else {
            right_owned.insert(magic);
        }
    }
    let mut magic_tags: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
    for row in
        sqlx::query("SELECT mt.magic_id, t.name FROM magic_tags mt JOIN tags t ON t.id = mt.tag_id")
            .fetch_all(&mut *tx)
            .await?
    {
        magic_tags
            .entry(row.try_get("magic_id")?)
            .or_default()
            .insert(row.try_get("name")?);
    }
    let mut object_tags: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in sqlx::query("SELECT go.name AS object_name, t.name AS tag_name FROM game_object_tags got JOIN game_objects go ON go.id = got.game_object_id JOIN tags t ON t.id = got.tag_id").fetch_all(&mut *tx).await? {
        object_tags.entry(row.try_get("object_name")?).or_default().insert(row.try_get("tag_name")?);
    }
    let mut counter_rules = BTreeMap::new();
    for row in sqlx::query("SELECT attacker.name AS attacker, target.name AS target, SUM(tcr.weight)::float8 AS weight FROM tag_counter_rules tcr JOIN tags attacker ON attacker.id = tcr.attacker_tag_id JOIN tags target ON target.id = tcr.target_tag_id GROUP BY attacker.name, target.name").fetch_all(&mut *tx).await? {
        let weight = row.try_get::<Option<f64>, _>("weight")?.unwrap_or(0.0);
        counter_rules.insert((row.try_get("attacker")?, row.try_get("target")?), fixed_raw(weight)?);
    }
    let (pve, scenario_map) = if let Some(id) = scenario_id {
        let scenario = pve_scenario_repository::find_by_id_on(&mut tx, id)
            .await?
            .ok_or_else(|| DataError::InvalidArgument(format!("Unknown PVE scenario: {id}")))?;
        let map = pve_scenario_repository::find_map_type(&mut *tx, id).await?;
        (Some((id, scenario)), map)
    } else {
        (None, None)
    };
    tx.commit().await?;
    Ok(BattleContentSnapshot {
        pve,
        scenario_map,
        profiles,
        parameters,
        magics,
        left_owned_magic_ids: left_owned.into_iter().collect(),
        right_owned_magic_ids: right_owned.into_iter().collect(),
        magic_tags,
        object_tags,
        counter_rules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_raw_preserves_sign_fraction_and_smallest_unit() {
        for (value, raw) in [
            (0.0, 0),
            (1.25, 5_368_709_120),
            (-1.25, -5_368_709_120),
            (1.0 / 4_294_967_296.0, 1),
            (-1.0 / 4_294_967_296.0, -1),
            (0.5 / 4_294_967_296.0, 0),
        ] {
            assert_eq!(fixed_raw(value).unwrap(), raw);
        }
        assert_eq!(fixed_raw(-2_147_483_648.0).unwrap(), i64::MIN);
    }
    #[test]
    fn fixed_raw_rejects_overflow_and_nonfinite_values() {
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            2_147_483_648.0,
            -2_147_483_649.0,
        ] {
            assert!(fixed_raw(value).is_err());
        }
    }
}
