//! Port of `J/game/domain/magic/parser/DatabaseMagicParser.java`.
//!
//! Java reads the `magics` rows through `MagicRepository` and the beans through Spring. The port
//! reads the rows through [`MagicCatalog`], which `ac-data` implements, and the beans through the
//! [`MagicRegistry`]. One parser serves every session (`Arc<DatabaseMagicParser>`), as the Java
//! singleton does.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use tracing::{info, warn};

use super::magic_parser::MagicParser;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::magic::magic::BoundMagic;
use crate::game::domain::magic::magic_registry::MagicRegistry;
use crate::game::dto::magic_info_dto::MagicInfoDto;

pub const INVALID_MAGIC_ID: i64 = 0;

/// The `magics` table as `DatabaseMagicParser` reads it (Java's `MagicRepository`).
pub trait MagicCatalog: Send + Sync {
    /// `getAllMagic()`: every `magics` row.
    fn get_all_magic(&self) -> Vec<MagicInfoDto>;
    /// `getAllMagic()` for a reload: `None` when the table could not be read, so the parser keeps
    /// the magics it already has instead of replacing them with an empty list. A catalog that
    /// cannot fail leaves the default.
    fn try_get_all_magic(&self) -> Option<Vec<MagicInfoDto>> {
        Some(self.get_all_magic())
    }
    /// `findUserMagicIds(userId)`: every magic id the user owns. Read once when a session is
    /// created (or when a debug user joins), on the request thread, never during a cast.
    fn find_user_magic_ids(&self, user_id: i64) -> Result<HashSet<i64>, MagicCatalogError>;
}

/// The `user_magics` read failed. Java lets the exception out of the session creation, which is
/// a 500.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct MagicCatalogError(pub String);

pub struct DatabaseMagicParser {
    // A card is a magic, so there is no combination to key on: the id on the card is the lookup.
    magic_id_map: RwLock<HashMap<i64, Arc<BoundMagic>>>,
    catalog: Arc<dyn MagicCatalog>,
    registry: Arc<MagicRegistry>,
}

impl std::fmt::Debug for DatabaseMagicParser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabaseMagicParser")
            .field("registry", &self.registry)
            .finish_non_exhaustive()
    }
}

impl DatabaseMagicParser {
    /// Builds the parser and loads the rows, as Java's `@PostConstruct init()`.
    pub fn new(catalog: Arc<dyn MagicCatalog>, registry: Arc<MagicRegistry>) -> Self {
        let parser = Self::new_unloaded(catalog, registry);
        parser.init();
        parser
    }

    /// Builds the parser without reading the catalog; the first lookup loads it.
    pub fn new_unloaded(catalog: Arc<dyn MagicCatalog>, registry: Arc<MagicRegistry>) -> Self {
        Self {
            magic_id_map: RwLock::new(HashMap::new()),
            catalog,
            registry,
        }
    }

    pub fn registry(&self) -> &Arc<MagicRegistry> {
        &self.registry
    }

    fn init(&self) {
        let Some(rows) = self.catalog.try_get_all_magic() else {
            return;
        };
        let mut loaded = HashMap::new();
        for magic_info_dto in rows {
            let name = magic_info_dto.name.unwrap_or_default();
            let Some(implementation) = self.registry.get_bean(&name) else {
                warn!("[Magic:Loading] magic ({}) bean is not available", name);
                continue;
            };
            let id = magic_info_dto.id.unwrap_or(INVALID_MAGIC_ID);
            let element = magic_info_dto.element.unwrap_or(ElementType::None);
            loaded.insert(
                id,
                Arc::new(BoundMagic::new(id, name, element, implementation)),
            );
        }
        let mut names: Vec<&str> = loaded.values().map(|magic| magic.name.as_str()).collect();
        names.sort_unstable();
        info!("[Magic:Loaded]: {:?}", names);
        *self.write_map() = loaded;
    }

    fn read_map(&self) -> std::sync::RwLockReadGuard<'_, HashMap<i64, Arc<BoundMagic>>> {
        self.magic_id_map
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_map(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<i64, Arc<BoundMagic>>> {
        self.magic_id_map
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn ensure_loaded(&self) {
        if self.read_map().is_empty() {
            self.init();
        }
    }

    /// Reloads now instead of leaving the map empty: an empty map is refilled by whichever
    /// thread asks next, which is usually a loop thread. `init` swaps the new map in whole, and
    /// a failed reload keeps the old one.
    pub fn invalidate_cache(&self) {
        self.init();
    }

    /// `parseMagicForBot(String magicName)`.
    pub fn parse_magic_for_bot_by_name(&self, magic_name: &str) -> Option<Arc<BoundMagic>> {
        self.ensure_loaded();

        if magic_name.trim().is_empty() {
            return None;
        }

        let Some(implementation) = self.registry.get_bean(magic_name) else {
            warn!(
                "[MagicNotFound] No magic bean found for name: {}",
                magic_name
            );
            return None;
        };

        // Java's bean is a singleton, so a bean that has a magics row comes back with the id the
        // row gave it.
        let bound = self
            .read_map()
            .values()
            .find(|magic| magic.name == magic_name)
            .cloned();
        // A bean with no magics row never went through init, so it carries no name to read
        // parameters under. The bean name is that name.
        let magic = bound.unwrap_or_else(|| {
            Arc::new(BoundMagic::new(
                INVALID_MAGIC_ID,
                magic_name,
                ElementType::None,
                implementation,
            ))
        });
        if magic.id <= 0 {
            warn!(
                "[MagicIdMissing] Magic '{}' has non-positive id ({}).",
                magic_name, magic.id
            );
        }
        Some(magic)
    }

    /// `parseMagicForBot(long magicId)`.
    pub fn parse_magic_for_bot(&self, magic_id: i64) -> Option<Arc<BoundMagic>> {
        self.get_magic(magic_id)
    }

    /// Every magic that has both a magics row and a bean. The bot prices the summon catalogue
    /// from it.
    pub fn get_all_magics(&self) -> Vec<Arc<BoundMagic>> {
        self.ensure_loaded();
        let mut magics: Vec<Arc<BoundMagic>> = self.read_map().values().cloned().collect();
        // Java copies a ConcurrentHashMap's values, whose order is the hash order of the ids. Sort
        // by id so callers see one stable order.
        magics.sort_by_key(|magic| magic.id);
        magics
    }

    pub fn get_magic(&self, magic_id: i64) -> Option<Arc<BoundMagic>> {
        self.ensure_loaded();

        if magic_id <= INVALID_MAGIC_ID {
            return None;
        }

        let magic = self.read_map().get(&magic_id).cloned();
        if magic.is_none() {
            warn!("[MagicNotFound] No magic mapped for id: {}", magic_id);
        }
        magic
    }
}

impl MagicParser for DatabaseMagicParser {
    fn parse_magic(
        &self,
        user_id: i64,
        magic_id: i64,
        owned_magic_ids: &HashSet<i64>,
    ) -> Option<Arc<BoundMagic>> {
        let magic = self.get_magic(magic_id)?;

        if !owned_magic_ids.contains(&magic.id) {
            info!(
                "[Magic:NotOwned] User {} does not have Magic(id:{}) yet. Rejecting magic cast.",
                user_id, magic.id
            );
            return None;
        }

        Some(magic)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::game::domain::magic::magic::Magic;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    struct Noop;
    impl Magic for Noop {
        fn run(&self, _: &GameContext, _: Master, _: Vector3) {}
    }

    #[derive(Default)]
    struct Catalog {
        loads: AtomicUsize,
        user_magic_reads: AtomicUsize,
        failing: std::sync::atomic::AtomicBool,
    }
    impl MagicCatalog for Catalog {
        fn try_get_all_magic(&self) -> Option<Vec<MagicInfoDto>> {
            if self.failing.load(Ordering::SeqCst) {
                self.loads.fetch_add(1, Ordering::SeqCst);
                return None;
            }
            Some(self.get_all_magic())
        }
        fn get_all_magic(&self) -> Vec<MagicInfoDto> {
            self.loads.fetch_add(1, Ordering::SeqCst);
            vec![
                MagicInfoDto {
                    id: Some(34),
                    name: Some("leafair".into()),
                    element: Some(ElementType::Nature),
                },
                MagicInfoDto {
                    id: Some(35),
                    name: Some("no_bean".into()),
                    element: None,
                },
            ]
        }
        fn find_user_magic_ids(&self, _user_id: i64) -> Result<HashSet<i64>, MagicCatalogError> {
            self.user_magic_reads.fetch_add(1, Ordering::SeqCst);
            Ok(HashSet::from([34]))
        }
    }

    fn parser() -> (Arc<Catalog>, DatabaseMagicParser) {
        let mut registry = MagicRegistry::new();
        registry.register("leafair", Arc::new(Noop));
        registry.register("rowless", Arc::new(Noop));
        let catalog = Arc::new(Catalog::default());
        let parser = DatabaseMagicParser::new(catalog.clone(), Arc::new(registry));
        (catalog, parser)
    }

    #[test]
    fn binds_rows_that_have_a_bean_and_skips_the_rest() {
        let (_, parser) = parser();
        let magic = parser.get_magic(34).unwrap();
        assert_eq!(
            (magic.id, magic.name.as_str(), magic.element),
            (34, "leafair", ElementType::Nature)
        );
        assert!(parser.get_magic(35).is_none());
        assert!(parser.get_magic(INVALID_MAGIC_ID).is_none());
        assert_eq!(parser.get_all_magics().len(), 1);
    }

    #[test]
    fn an_owned_magic_resolves_without_any_catalog_call() {
        let (catalog, parser) = parser();
        let magic = parser.parse_magic(1, 34, &HashSet::from([34]));

        assert_eq!(magic.unwrap().id, 34);
        assert_eq!(catalog.loads.load(Ordering::SeqCst), 1);
        assert_eq!(catalog.user_magic_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn an_unowned_magic_is_refused_without_any_catalog_call() {
        let (catalog, parser) = parser();

        assert!(parser.parse_magic(1, 34, &HashSet::from([35])).is_none());
        assert!(parser.parse_magic(1, 34, &HashSet::new()).is_none());
        assert_eq!(catalog.loads.load(Ordering::SeqCst), 1);
        assert_eq!(catalog.user_magic_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_bot_bean_without_a_row_is_named_after_the_bean() {
        let (_, parser) = parser();
        assert_eq!(
            parser.parse_magic_for_bot_by_name("leafair").unwrap().id,
            34
        );
        let rowless = parser.parse_magic_for_bot_by_name("rowless").unwrap();
        assert_eq!((rowless.id, rowless.name.as_str()), (0, "rowless"));
        assert!(parser.parse_magic_for_bot_by_name(" ").is_none());
        assert!(parser.parse_magic_for_bot_by_name("missing").is_none());
    }

    #[test]
    fn invalidate_cache_reloads_before_the_next_lookup() {
        let (catalog, parser) = parser();
        parser.invalidate_cache();
        assert_eq!(catalog.loads.load(Ordering::SeqCst), 2);
        assert!(parser.get_magic(34).is_some());
        assert_eq!(parser.get_all_magics().len(), 1);
        assert_eq!(catalog.loads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_failed_reload_keeps_the_magics_loaded_before() {
        let (catalog, parser) = parser();
        catalog.failing.store(true, Ordering::SeqCst);
        parser.invalidate_cache();
        assert!(parser.get_magic(34).is_some());
        assert_eq!(catalog.loads.load(Ordering::SeqCst), 2);
    }
}
