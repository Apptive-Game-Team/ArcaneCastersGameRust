//! Port of `J/local/LocalDatabase.java`: the in-memory database of a locally hosted server and
//! the version of the static data loaded into it, which the launcher reports in the `ready` line.
//!
//! Java fills an H2 database and runs the shared repositories' SQL against it. Here every query
//! the session code makes is a method over the imported [`Tables`], each one answering what the
//! `ac-data` query of the same name answers on Postgres. [`local_store`](super::local_store)
//! puts them behind the store and catalog traits.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

use ac_data::auth::user_repository::NOVICE_PROGRESS_PER_WIN;
use ac_data::bot::bot_persona::{
    BotBrainType, BotPersona, BotTemperament, BotTier, is_bot, normalize_llm_model,
};
use ac_data::deck::deck_repository::CardsDto;
use ac_data::game::mmr_service::{
    DEFAULT_MMR, RatingRef, ResultMmr, ResultType, compute_match_ratings,
};
use ac_data::game::parameter_service::ParameterCache;
use ac_data::game::pve_scenario_repository::{
    PveInstallObject, PveScenario, PveScenarioAction, PveScenarioEvent, PveScenarioRules, PveShield,
};
use ac_data::{DataError, DataResult};
use serde_json::{Value, json};
use tracing::{info, warn};

use super::local_startup_exception::LocalStartupException;
use super::local_static_data_importer::{Cell, ImportedStaticData, Table, Tables};

pub type TagSet = Arc<BTreeSet<String>>;

/// One owned magic is three copies, as in the lobby's `user_magics` rows.
pub const OWNED_MAGIC_COUNT: i64 = 3;

#[derive(Default)]
struct TagCaches {
    magic_tags: HashMap<i64, TagSet>,
    game_object_tags: HashMap<String, TagSet>,
    counter_weight: HashMap<(BTreeSet<String>, BTreeSet<String>), f64>,
}

pub struct LocalDatabase {
    static_version: String,
    tables: RwLock<Tables>,
    // The caches the shared server keeps in ParameterService and TagRepository. Lookups run on
    // the loop thread every frame a prefab or a bot asks, and a cached answer spares the scan.
    parameter_cache: ParameterCache,
    tag_caches: Mutex<TagCaches>,
}

/// A row of `table`, read by column name.
struct RowRef<'a> {
    table: &'a Table,
    row: &'a [Cell],
}

impl<'a> RowRef<'a> {
    fn cell(&self, column: &str) -> &'a Cell {
        &self.row[self.table.column(column)]
    }

    fn i64(&self, column: &str) -> Option<i64> {
        self.cell(column).as_i64()
    }

    fn i32(&self, column: &str) -> Option<i32> {
        self.i64(column).and_then(|value| i32::try_from(value).ok())
    }

    fn f64(&self, column: &str) -> Option<f64> {
        self.cell(column).as_f64()
    }

    fn str(&self, column: &str) -> Option<&'a str> {
        self.cell(column).as_str()
    }

    fn string(&self, column: &str) -> Option<String> {
        self.str(column).map(str::to_string)
    }

    fn bool(&self, column: &str) -> Option<bool> {
        self.cell(column).as_bool()
    }
}

fn rows<'a>(tables: &'a Tables, name: &str) -> impl Iterator<Item = RowRef<'a>> {
    let table = tables.table(name);
    table.rows.iter().map(move |row| RowRef { table, row })
}

fn missing(table: &str, column: &str) -> DataError {
    DataError::InvalidArgument(format!("{table}.{column} is null"))
}

impl LocalDatabase {
    pub fn new(imported: ImportedStaticData) -> Self {
        Self {
            static_version: imported.static_version,
            tables: RwLock::new(imported.tables),
            parameter_cache: ParameterCache::default(),
            tag_caches: Mutex::new(TagCaches::default()),
        }
    }

    pub fn static_version(&self) -> &str {
        &self.static_version
    }

    fn read(&self) -> RwLockReadGuard<'_, Tables> {
        self.tables
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, Tables> {
        self.tables
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn tag_caches(&self) -> MutexGuard<'_, TagCaches> {
        self.tag_caches
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `ParameterService.invalidateCache` and `TagRepository.invalidateCache`.
    pub fn invalidate_cache(&self) {
        self.parameter_cache.invalidate();
        *self.tag_caches() = TagCaches::default();
    }

    /// Inserts one row the way an SQL insert naming these columns would; tests add scenarios
    /// with it. Caches are cleared, as an admin edit would clear them.
    pub fn insert(
        &self,
        table: &str,
        values: &[(&str, Value)],
    ) -> Result<(), LocalStartupException> {
        self.write().table_mut(table).insert(values)?;
        self.invalidate_cache();
        Ok(())
    }

    /// `UPDATE parameter_values SET value = ...` for one object and parameter; returns the rows
    /// changed. The cache is not cleared, as on the shared server: call
    /// [`invalidate_cache`](Self::invalidate_cache).
    pub fn set_parameter_value(&self, game_object: &str, parameter: &str, value: f64) -> usize {
        let mut tables = self.write();
        let game_object_ids = ids_named(&tables, "game_objects", game_object);
        let parameter_ids = ids_named(&tables, "parameters", parameter);
        let values = tables.table_mut("parameter_values");
        let (object_column, parameter_column, value_column) = (
            values.column("game_object_id"),
            values.column("parameter_id"),
            values.column("value"),
        );
        let mut changed = 0;
        for row in &mut values.rows {
            let object_matches = row[object_column]
                .as_i64()
                .is_some_and(|id| game_object_ids.contains(&id));
            let parameter_matches = row[parameter_column]
                .as_i64()
                .is_some_and(|id| parameter_ids.contains(&id));
            if object_matches && parameter_matches {
                row[value_column] = Cell::Float(value);
                changed += 1;
            }
        }
        changed
    }

    // ---- ParameterRepository ----

    /// `getParameterValue`: the object name is lower-cased before the lookup, and a NULL value
    /// reads as no value. Hits and misses are both cached.
    pub fn find_parameter_value(&self, game_object: &str, parameter: &str) -> Option<f64> {
        if let Some(cached) = self.parameter_cache.get(game_object, parameter) {
            return cached;
        }
        let value = {
            let tables = self.read();
            let game_object_ids = ids_named(&tables, "game_objects", &game_object.to_lowercase());
            let parameter_ids = ids_named(&tables, "parameters", parameter);
            rows(&tables, "parameter_values")
                .find(|row| {
                    row.i64("game_object_id")
                        .is_some_and(|id| game_object_ids.contains(&id))
                        && row
                            .i64("parameter_id")
                            .is_some_and(|id| parameter_ids.contains(&id))
                })
                .and_then(|row| row.f64("value"))
        };
        self.parameter_cache.put(game_object, parameter, value);
        value
    }

    /// `snapshot`: every value keyed by `lower(object name) + "." + parameter name`; a NULL value
    /// reads as 0.0.
    pub fn parameter_snapshot(&self) -> std::collections::BTreeMap<String, f64> {
        let tables = self.read();
        let names = |table: &str| -> HashMap<i64, String> {
            rows(&tables, table)
                .filter_map(|row| Some((row.i64("id")?, row.string("name")?)))
                .collect()
        };
        let objects = names("game_objects");
        let parameters = names("parameters");
        rows(&tables, "parameter_values")
            .filter_map(|row| {
                let object = objects.get(&row.i64("game_object_id")?)?;
                let parameter = parameters.get(&row.i64("parameter_id")?)?;
                Some((
                    format!("{}.{}", object.to_lowercase(), parameter),
                    row.f64("value").unwrap_or(0.0),
                ))
            })
            .collect()
    }

    // ---- MagicRepository ----

    /// `getAllMagic`: id, name and element of every magic.
    pub fn get_all_magic(&self) -> Vec<(i64, String, Option<String>)> {
        rows(&self.read(), "magics")
            .filter_map(|row| Some((row.i64("id")?, row.string("name")?, row.string("element"))))
            .collect()
    }

    pub fn find_user_magic_ids(&self, user_id: i64) -> HashSet<i64> {
        rows(&self.read(), "user_magics")
            .filter(|row| row.i64("user_id") == Some(user_id))
            .filter_map(|row| row.i64("magic_id"))
            .collect()
    }

    /// How many of `magic_ids` (distinct) are magics.
    pub fn count_known_magics(&self, magic_ids: &[i64]) -> usize {
        let tables = self.read();
        let known: BTreeSet<i64> = rows(&tables, "magics")
            .filter_map(|row| row.i64("id"))
            .collect();
        magic_ids
            .iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|magic_id| known.contains(magic_id))
            .count()
    }

    // ---- TagRepository ----

    pub fn get_magic_tags(&self, magic_id: i64) -> TagSet {
        if let Some(cached) = self.tag_caches().magic_tags.get(&magic_id) {
            return cached.clone();
        }
        let tags = {
            let tables = self.read();
            let tag_ids: Vec<i64> = rows(&tables, "magic_tags")
                .filter(|row| row.i64("magic_id") == Some(magic_id))
                .filter_map(|row| row.i64("tag_id"))
                .collect();
            Arc::new(tag_names(&tables, &tag_ids))
        };
        self.tag_caches().magic_tags.insert(magic_id, tags.clone());
        tags
    }

    pub fn get_game_object_tags(&self, game_object_name: &str) -> TagSet {
        if let Some(cached) = self.tag_caches().game_object_tags.get(game_object_name) {
            return cached.clone();
        }
        let tags = {
            let tables = self.read();
            let object_ids = ids_named(&tables, "game_objects", game_object_name);
            let tag_ids: Vec<i64> = rows(&tables, "game_object_tags")
                .filter(|row| {
                    row.i64("game_object_id")
                        .is_some_and(|id| object_ids.contains(&id))
                })
                .filter_map(|row| row.i64("tag_id"))
                .collect();
            Arc::new(tag_names(&tables, &tag_ids))
        };
        self.tag_caches()
            .game_object_tags
            .insert(game_object_name.to_string(), tags.clone());
        tags
    }

    /// The sum of the weights of the rules whose attacker tag is one of `attacker_tags` and
    /// whose target tag is one of `target_tags`; 0 when either set is empty.
    pub fn get_counter_weight(
        &self,
        attacker_tags: &BTreeSet<String>,
        target_tags: &BTreeSet<String>,
    ) -> f64 {
        if attacker_tags.is_empty() || target_tags.is_empty() {
            return 0.0;
        }
        let key = (attacker_tags.clone(), target_tags.clone());
        if let Some(cached) = self.tag_caches().counter_weight.get(&key) {
            return *cached;
        }
        let weight = {
            let tables = self.read();
            let names: HashMap<i64, String> = rows(&tables, "tags")
                .filter_map(|row| Some((row.i64("id")?, row.string("name")?)))
                .collect();
            let named_in = |tag_id: Option<i64>, set: &BTreeSet<String>| {
                tag_id
                    .and_then(|id| names.get(&id))
                    .is_some_and(|name| set.contains(name))
            };
            rows(&tables, "tag_counter_rules")
                .filter(|row| {
                    named_in(row.i64("attacker_tag_id"), attacker_tags)
                        && named_in(row.i64("target_tag_id"), target_tags)
                })
                .filter_map(|row| row.f64("weight"))
                .sum()
        };
        self.tag_caches().counter_weight.insert(key, weight);
        weight
    }

    // ---- PveScenarioRepository ----

    /// `findMapType`: the `map_type` of the stage the scenario belongs to.
    pub fn find_map_type(&self, scenario_id: i64) -> Option<String> {
        let tables = self.read();
        let stage_id = rows(&tables, "scenarios")
            .find(|row| row.i64("id") == Some(scenario_id))?
            .i64("stage_id")?;
        rows(&tables, "stages")
            .find(|row| row.i64("id") == Some(stage_id))
            .and_then(|row| row.string("map_type"))
    }

    /// `findById`: `None` for a scenario with no installer, no objective and no Survive rule.
    pub fn find_scenario(&self, scenario_id: i64) -> DataResult<Option<PveScenario>> {
        let tables = self.read();
        let of_scenario = |table: &str| -> Vec<RowRef<'_>> {
            let mut found: Vec<RowRef<'_>> = rows(&tables, table)
                .filter(|row| row.i64("scenario_id") == Some(scenario_id))
                .collect();
            found.sort_by_key(|row| row.i64("sort_order"));
            found
        };

        let installers = of_scenario("pve_scenario_installers")
            .iter()
            .map(|row| {
                let required = |column: &str| {
                    row.i32(column)
                        .ok_or_else(|| missing("pve_scenario_installers", column))
                };
                Ok(PveInstallObject {
                    installer_id: row.string("installer_id").unwrap_or_default(),
                    prefab_type: row.string("prefab_type").unwrap_or_default(),
                    master: row.string("master").unwrap_or_default(),
                    position_x: required("position_x")?,
                    position_y: required("position_y")?,
                    position_z: required("position_z")?,
                    max_hp: row.i32("max_hp"),
                })
            })
            .collect::<DataResult<Vec<_>>>()?;
        let objectives: Vec<String> = of_scenario("pve_scenario_objectives")
            .iter()
            .filter_map(|row| row.string("installer_id"))
            .collect();
        let rules = rows(&tables, "pve_scenario_rules")
            .find(|row| row.i64("scenario_id") == Some(scenario_id))
            .map(|row| PveScenarioRules {
                win_condition: row.string("win_condition").unwrap_or_default(),
                survive_seconds: row.i32("survive_seconds"),
            })
            .unwrap_or_else(PveScenarioRules::default_rules);
        if installers.is_empty() && objectives.is_empty() && rules.win_condition != "Survive" {
            return Ok(None);
        }

        let mut events = Vec::new();
        for row in of_scenario("pve_scenario_events") {
            let row_id = row.i64("id");
            let mut lines: Vec<RowRef<'_>> = rows(&tables, "pve_scenario_event_lines")
                .filter(|line| line.i64("event_row_id") == row_id)
                .collect();
            lines.sort_by_key(|line| line.i64("line_order"));
            let mut actions: Vec<RowRef<'_>> = rows(&tables, "pve_scenario_event_actions")
                .filter(|action| action.i64("event_row_id") == row_id)
                .collect();
            actions.sort_by_key(|action| action.i64("action_order"));
            events.push(PveScenarioEvent {
                event_id: row.string("event_id").unwrap_or_default(),
                trigger_type: row.string("trigger_type").unwrap_or_default(),
                trigger_value: row
                    .i32("trigger_value")
                    .ok_or_else(|| missing("pve_scenario_events", "trigger_value"))?,
                target_installer_id: row.string("target_installer_id"),
                speaker_installer_id: row.string("speaker_installer_id"),
                message_key: row.string("message_key"),
                lines: lines
                    .iter()
                    .filter_map(|line| line.string("line_text"))
                    .collect(),
                actions: actions
                    .iter()
                    .map(to_action)
                    .collect::<DataResult<Vec<_>>>()?,
            });
        }

        let mut shields: Vec<PveShield> = rows(&tables, "pve_scenario_shields")
            .filter(|row| row.i64("scenario_id") == Some(scenario_id))
            .map(|row| PveShield {
                installer_id: row.string("installer_id").unwrap_or_default(),
                source_installer_id: row.string("source_installer_id").unwrap_or_default(),
            })
            .collect();
        shields.sort_by(|a, b| {
            (&a.installer_id, &a.source_installer_id)
                .cmp(&(&b.installer_id, &b.source_installer_id))
        });

        Ok(Some(PveScenario {
            objectives,
            installers,
            events,
            rules,
            shields,
        }))
    }

    // ---- UserRepository, MmrService, UserScenarioService ----

    /// `getMmr`: the rating of a user row, 1000 when there is none.
    pub fn fetch_rating(&self, participant_id: i64) -> i16 {
        rows(&self.read(), "users")
            .find(|row| row.i64("id") == Some(participant_id))
            .and_then(|row| row.i64("mmr"))
            .and_then(|mmr| i16::try_from(mmr).ok())
            .unwrap_or(DEFAULT_MMR)
    }

    pub fn resolve_rating_ref(&self, participant_id: i64) -> RatingRef {
        RatingRef {
            participant_id,
            storage_id: participant_id,
            bot: is_bot(participant_id),
            rating: self.fetch_rating(participant_id),
        }
    }

    pub fn save_match_result(
        &self,
        left: RatingRef,
        right: RatingRef,
        new_left: i16,
        new_right: i16,
    ) {
        let mut tables = self.write();
        update_user(
            &mut tables,
            left.storage_id,
            "mmr",
            Cell::Int(i64::from(new_left)),
        );
        update_user(
            &mut tables,
            right.storage_id,
            "mmr",
            Cell::Int(i64::from(new_right)),
        );
    }

    /// `updateMatchResult`: practice preserves human ratings; rated PVP updates both sides.
    pub fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        outcome_left: ResultType,
        rate_humans_against_bots: bool,
    ) -> ResultMmr {
        let mut tables = self.write();
        let rating = |tables: &Tables, user_id: i64| {
            rows(tables, "users")
                .find(|row| row.i64("id") == Some(user_id))
                .and_then(|row| row.i64("mmr"))
                .and_then(|mmr| i16::try_from(mmr).ok())
                .unwrap_or(DEFAULT_MMR)
        };
        let rating_a = rating(&tables, left_user_id);
        let rating_b = rating(&tables, right_user_id);
        let (bot_a, bot_b) = (is_bot(left_user_id), is_bot(right_user_id));
        let (new_a, new_b) = compute_match_ratings(
            rating_a,
            rating_b,
            bot_a,
            bot_b,
            outcome_left,
            rate_humans_against_bots,
        );
        let bot_match = bot_a || bot_b;
        if rate_humans_against_bots || !bot_match || bot_a {
            update_user(
                &mut tables,
                left_user_id,
                "mmr",
                Cell::Int(i64::from(new_a)),
            );
        }
        if rate_humans_against_bots || !bot_match || bot_b {
            update_user(
                &mut tables,
                right_user_id,
                "mmr",
                Cell::Int(i64::from(new_b)),
            );
        }
        ResultMmr {
            rating_a,
            rating_b,
            new_a,
            new_b,
        }
    }

    /// Bots are never marked online.
    pub fn mark_online(&self, user_id: i64) {
        if user_id < 0 {
            return;
        }
        update_user(
            &mut self.write(),
            user_id,
            "status",
            Cell::Text("Online".into()),
        );
    }

    pub fn increment_total_wins(&self, user_id: i64) {
        let mut tables = self.write();
        let wins = rows(&tables, "users")
            .find(|row| row.i64("id") == Some(user_id))
            .map(|row| row.i64("total_wins").unwrap_or(0));
        if let Some(wins) = wins {
            update_user(&mut tables, user_id, "total_wins", Cell::Int(wins + 1));
        }
    }

    /// 0.5 to 1.0; bots and unknown users answer 1.0.
    pub fn novice_progress(&self, user_id: i64) -> f64 {
        if user_id < 0 {
            return 1.0;
        }
        rows(&self.read(), "users")
            .find(|row| row.i64("id") == Some(user_id))
            .and_then(|row| row.f64("novice_progress"))
            .unwrap_or(1.0)
    }

    /// Moves the player along the tutorial by one win, never past the end.
    pub fn advance_novice_progress(&self, user_id: i64) {
        if user_id < 0 {
            return;
        }
        let mut tables = self.write();
        let progress = rows(&tables, "users")
            .find(|row| row.i64("id") == Some(user_id))
            .and_then(|row| row.f64("novice_progress"));
        let Some(progress) = progress.filter(|progress| *progress < 1.0) else {
            return;
        };
        let advanced = json!((progress + NOVICE_PROGRESS_PER_WIN).min(1.0));
        let users = tables.table("users");
        let column = &users.spec.columns[users.column("novice_progress")];
        if let Ok(cell) = super::local_static_data_importer::bind(users.spec, column, &advanced) {
            update_user(&mut tables, user_id, "novice_progress", cell);
            info!(
                "[User] Advanced novice progress by {}; userId: {}",
                NOVICE_PROGRESS_PER_WIN, user_id
            );
        }
    }

    /// `markFinished`: UPDATE only, so a missing row is logged and never created.
    pub fn mark_scenario_finished(&self, user_id: i64, scenario_id: Option<i64>) {
        let Some(scenario_id) = scenario_id else {
            return;
        };
        if user_id < 0 {
            return;
        }
        let mut tables = self.write();
        let table = tables.table_mut("user_scenarios");
        let (user_column, scenario_column, state_column) = (
            table.column("user_id"),
            table.column("scenario_id"),
            table.column("state"),
        );
        let mut updated = 0;
        for row in &mut table.rows {
            if row[user_column].as_i64() == Some(user_id)
                && row[scenario_column].as_i64() == Some(scenario_id)
            {
                row[state_column] = Cell::Text("FINISHED".into());
                updated += 1;
            }
        }
        if updated == 0 {
            warn!(
                "[UserScenario] No scenario row updated; userId: {}, scenarioId: {}",
                user_id, scenario_id
            );
        }
    }

    // ---- DeckRepository ----

    /// `getSelectedDeck`: the magics of the user's selected deck with their counts.
    pub fn get_selected_deck(&self, user_id: i64) -> Vec<CardsDto> {
        let tables = self.read();
        let Some(deck_id) = rows(&tables, "users")
            .find(|row| row.i64("id") == Some(user_id))
            .and_then(|row| row.i64("selected_deck_id"))
        else {
            return Vec::new();
        };
        if !rows(&tables, "decks").any(|row| row.i64("id") == Some(deck_id)) {
            return Vec::new();
        }
        let names = magic_names(&tables);
        rows(&tables, "deck_cards")
            .filter(|row| row.i64("deck_id") == Some(deck_id))
            .filter_map(|row| {
                let id = row.i64("magic_id")?;
                Some(CardsDto {
                    id,
                    name: names.get(&id)?.clone(),
                    count: row.i32("count").unwrap_or(1),
                })
            })
            .collect()
    }

    /// `getMagics`: each magic of `magic_ids` once, with count 1.
    pub fn get_magics(&self, magic_ids: &[i64]) -> Vec<CardsDto> {
        let tables = self.read();
        rows(&tables, "magics")
            .filter(|row| row.string("purpose").as_deref().unwrap_or("PLAYER") == "PLAYER")
            .filter_map(|row| {
                let id = row.i64("id")?;
                magic_ids.contains(&id).then(|| CardsDto {
                    id,
                    name: row.string("name").unwrap_or_default(),
                    count: 1,
                })
            })
            .collect()
    }

    // ---- BotPersonaRepository ----

    /// `findAll`, ordered by user id.
    pub fn find_all_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        let tables = self.read();
        let mut personas = rows(&tables, "bot_personas")
            .map(|row| to_persona(&row))
            .collect::<DataResult<Vec<_>>>()?;
        personas.sort_by_key(|persona| persona.user_id);
        Ok(personas)
    }

    /// Whether `provider` has an `llm_api_keys` row that is not marked unavailable. The table is
    /// empty unless the static data carries it; a row with any `unavailable_until` counts as
    /// unavailable, since the stored timestamp text is not compared with the clock.
    pub fn has_available_llm_key(&self, provider: &str) -> bool {
        rows(&self.read(), "llm_api_keys").any(|row| {
            row.str("provider") == Some(provider) && row.cell("unavailable_until") == &Cell::Null
        })
    }

    pub fn find_mmr_by_user_ids(&self, user_ids: &[i64]) -> HashMap<i64, i32> {
        rows(&self.read(), "users")
            .filter_map(|row| {
                let id = row.i64("id")?;
                let mmr = i32::try_from(row.i64("mmr")?).ok()?;
                user_ids.contains(&id).then_some((id, mmr))
            })
            .collect()
    }

    // ---- LocalSessionService.writePlayer ----

    /// The player's row, owned magics and selected deck, replacing whatever an earlier session
    /// wrote. One write lock, so nothing reads a half written player (Java's transaction).
    pub fn write_player(
        &self,
        user_id: i64,
        novice_progress: f64,
        owned_magic_ids: &[i64],
        deck_magic_ids: &[i64],
    ) -> Result<(), LocalStartupException> {
        let mut tables = self.write();
        let progress = json!(novice_progress);
        if rows(&tables, "users").any(|row| row.i64("id") == Some(user_id)) {
            let users = tables.table("users");
            let column = &users.spec.columns[users.column("novice_progress")];
            let cell = super::local_static_data_importer::bind(users.spec, column, &progress)?;
            update_user(&mut tables, user_id, "novice_progress", cell);
            update_user(&mut tables, user_id, "status", Cell::Text("Online".into()));
        } else {
            tables
                .table_mut("users")
                .insert(&[("id", json!(user_id)), ("novice_progress", progress)])?;
        }

        let user_magics = tables.table_mut("user_magics");
        let user_column = user_magics.column("user_id");
        user_magics
            .rows
            .retain(|row| row[user_column].as_i64() != Some(user_id));
        let mut owned: Vec<i64> = Vec::new();
        for magic_id in owned_magic_ids {
            if !owned.contains(magic_id) {
                owned.push(*magic_id);
            }
        }
        for magic_id in owned {
            user_magics.insert(&[
                ("user_id", json!(user_id)),
                ("magic_id", json!(magic_id)),
                ("count", json!(OWNED_MAGIC_COUNT)),
            ])?;
        }

        update_user(&mut tables, user_id, "selected_deck_id", Cell::Null);
        let decks = tables.table("decks");
        let (deck_id_column, deck_user_column) = (decks.column("id"), decks.column("user_id"));
        let old_decks: Vec<i64> = decks
            .rows
            .iter()
            .filter(|row| row[deck_user_column].as_i64() == Some(user_id))
            .filter_map(|row| row[deck_id_column].as_i64())
            .collect();
        let deck_cards = tables.table_mut("deck_cards");
        let card_deck_column = deck_cards.column("deck_id");
        deck_cards.rows.retain(|row| {
            !row[card_deck_column]
                .as_i64()
                .is_some_and(|deck_id| old_decks.contains(&deck_id))
        });
        let decks = tables.table_mut("decks");
        decks
            .rows
            .retain(|row| row[deck_user_column].as_i64() != Some(user_id));
        decks.insert(&[("name", json!("local")), ("user_id", json!(user_id))])?;
        let deck_id = decks
            .rows
            .iter()
            .filter(|row| row[deck_user_column].as_i64() == Some(user_id))
            .filter_map(|row| row[deck_id_column].as_i64())
            .max()
            .ok_or_else(|| LocalStartupException::new("the local deck was not written"))?;

        let mut counts: Vec<(i64, i64)> = Vec::new();
        for magic_id in deck_magic_ids {
            match counts.iter_mut().find(|(id, _)| id == magic_id) {
                Some((_, count)) => *count += 1,
                None => counts.push((*magic_id, 1)),
            }
        }
        let deck_cards = tables.table_mut("deck_cards");
        for (magic_id, count) in counts {
            deck_cards.insert(&[
                ("deck_id", json!(deck_id)),
                ("magic_id", json!(magic_id)),
                ("count", json!(count)),
            ])?;
        }
        update_user(&mut tables, user_id, "selected_deck_id", Cell::Int(deck_id));
        Ok(())
    }

    /// Read access for tests: the value of `column` in every row of `table`.
    pub fn column_values(&self, table: &str, column: &str) -> Vec<Cell> {
        let tables = self.read();
        let table = tables.table(table);
        let index = table.column(column);
        table.rows.iter().map(|row| row[index].clone()).collect()
    }
}

fn update_user(tables: &mut Tables, user_id: i64, column: &str, value: Cell) {
    let users = tables.table_mut("users");
    let (id_column, value_column) = (users.column("id"), users.column(column));
    for row in &mut users.rows {
        if row[id_column].as_i64() == Some(user_id) {
            row[value_column] = value.clone();
        }
    }
}

fn ids_named(tables: &Tables, table: &str, name: &str) -> Vec<i64> {
    rows(tables, table)
        .filter(|row| row.str("name") == Some(name))
        .filter_map(|row| row.i64("id"))
        .collect()
}

fn tag_names(tables: &Tables, tag_ids: &[i64]) -> BTreeSet<String> {
    rows(tables, "tags")
        .filter(|row| row.i64("id").is_some_and(|id| tag_ids.contains(&id)))
        .filter_map(|row| row.string("name"))
        .collect()
}

fn magic_names(tables: &Tables) -> HashMap<i64, String> {
    rows(tables, "magics")
        .filter(|row| row.string("purpose").as_deref().unwrap_or("PLAYER") == "PLAYER")
        .filter_map(|row| Some((row.i64("id")?, row.string("name")?)))
        .collect()
}

fn to_persona(row: &RowRef<'_>) -> DataResult<BotPersona> {
    let required_i32 = |column: &str| {
        row.i32(column)
            .ok_or_else(|| missing("bot_personas", column))
    };
    Ok(BotPersona {
        user_id: row
            .i64("user_id")
            .ok_or_else(|| missing("bot_personas", "user_id"))?,
        name: row.string("name").unwrap_or_default(),
        tier: BotTier::parse(row.str("tier").unwrap_or_default())?,
        thinking_time_ms: required_i32("thinking_time_ms")?,
        reaction_interval_frames: required_i32("reaction_interval_frames")?,
        counter_aggression: row.f64("counter_aggression").unwrap_or(0.25),
        enabled: row.bool("enabled").unwrap_or(true),
        hospitality: row.bool("hospitality").unwrap_or(false),
        temperament: BotTemperament::parse(row.str("temperament").unwrap_or_default())?,
        brain_type: BotBrainType::from_database(row.str("brain_type")),
        llm_model: normalize_llm_model(row.str("llm_model")),
    })
}

fn to_action(row: &RowRef<'_>) -> DataResult<PveScenarioAction> {
    let action_type = row.str("action_type").unwrap_or_default();
    let prefab_type = row.string("prefab_type");
    // Java parses prefab_type with PrefabType.valueOf, which throws on null for the first two.
    let require_prefab = |prefab: Option<String>| {
        prefab.ok_or_else(|| {
            DataError::InvalidArgument(format!("prefab_type is null for action {action_type}"))
        })
    };
    Ok(match action_type {
        "SpawnWave" => PveScenarioAction::SpawnWave {
            prefab_type: require_prefab(prefab_type)?,
            count: row.i32("count"),
            position_x: row.i32("position_x"),
            position_z: row.i32("position_z"),
        },
        "InstallObject" => PveScenarioAction::InstallObject {
            installer_id: row.string("installer_id"),
            prefab_type: require_prefab(prefab_type)?,
            position_x: row.i32("position_x"),
            position_z: row.i32("position_z"),
            max_hp: row.i32("max_hp"),
        },
        "SetSpawner" => PveScenarioAction::SetSpawner {
            installer_id: row.string("installer_id"),
            count: row.i32("count"),
            prefab_type,
            interval_seconds: row.f64("interval_seconds").map(|seconds| seconds as f32),
        },
        "PullPlayerUnits" => PveScenarioAction::PullPlayerUnits {
            installer_id: row.string("installer_id"),
        },
        "PlayBgm" => PveScenarioAction::PlayBgm {
            bgm_key: row.string("bgm_key"),
        },
        other => {
            return Err(DataError::InvalidArgument(format!(
                "Unknown action_type: {other}"
            )));
        }
    })
}
