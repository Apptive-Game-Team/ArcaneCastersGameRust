// Ported from J/game/domain/magic/parser.
pub mod database_magic_parser;
pub mod magic_parser;

pub use database_magic_parser::{
    DatabaseMagicParser, INVALID_MAGIC_ID, MagicCatalog, MagicCatalogError,
};
pub use magic_parser::MagicParser;
