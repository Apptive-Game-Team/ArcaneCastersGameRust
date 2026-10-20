//! `MagicRepository` as the [`MagicCatalog`] `DatabaseMagicParser` reads.

use std::collections::HashSet;

use ac_data::PgPool;
use ac_data::game::magic_repository;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::parser::database_magic_parser::{MagicCatalog, MagicCatalogError};
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use tokio::runtime::Handle;
use tracing::error;

pub struct DatabaseMagicCatalog {
    pool: PgPool,
    handle: Handle,
}

impl DatabaseMagicCatalog {
    pub fn new(pool: PgPool, handle: Handle) -> Self {
        Self { pool, handle }
    }
}

/// `ElementType.valueOf`; `ac-data` already maps unknown values to `NONE`.
pub fn element_type_of(name: &str) -> ElementType {
    match name {
        "FIRE" => ElementType::Fire,
        "WATER" => ElementType::Water,
        "NATURE" => ElementType::Nature,
        "LIGHTNING" => ElementType::Lightning,
        "ROCK" => ElementType::Rock,
        "WIND" => ElementType::Wind,
        _ => ElementType::None,
    }
}

impl MagicCatalog for DatabaseMagicCatalog {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        self.try_get_all_magic().unwrap_or_default()
    }

    fn try_get_all_magic(&self) -> Option<Vec<MagicInfoDto>> {
        match self
            .handle
            .block_on(magic_repository::get_all_magic(&self.pool))
        {
            Ok(magics) => Some(
                magics
                    .into_iter()
                    .map(|magic| MagicInfoDto {
                        id: Some(magic.id),
                        element: Some(element_type_of(&magic.element)),
                        name: Some(magic.name),
                    })
                    .collect(),
            ),
            Err(failure) => {
                // Java's init throws: the parser keeps what it has, and stays empty if it had
                // nothing, so the next lookup retries.
                error!("[Magic:Loading] failed to read the magics table: {failure}");
                None
            }
        }
    }

    fn find_user_magic_ids(&self, user_id: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        self.handle
            .block_on(magic_repository::find_user_magic_ids(&self.pool, user_id))
            .map_err(|failure| {
                MagicCatalogError(format!(
                    "failed to read user_magics; userId: {user_id}: {failure}"
                ))
            })
    }
}
