//! The bot's magic catalogue ([`BotMagicCatalog`]) over `DatabaseMagicParser`.
//!
//! The brain runs on the bot executor, so it gets plain immutable records built from the parsed
//! magics, never the magic beans themselves. The records are built on first use and rebuilt after
//! an admin invalidation, like the parser's own map.

use std::sync::{Arc, RwLock};

use ac_sim::game::domain::bot::bot_magic::{
    BotMagic, BotMagicCatalog, BotMagicKind, INVALID_MAGIC_ID, SummonedBodies,
};
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::parameters::Parameters;

use crate::game::service::cache_invalidation::CacheInvalidation;

/// What the bot reads of one magic, copied out of the bean once.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedBotMagic {
    pub id: i64,
    pub name: String,
    pub element: ElementType,
    pub kind: BotMagicKind,
    pub class_name: String,
    pub summoning: Option<SummonedBodies>,
}

impl ParsedBotMagic {
    pub fn from_bound(magic: &BoundMagic, parameters: &Parameters) -> Self {
        let summoning = magic.as_object_summoning().map(|summoning| SummonedBodies {
            prefab: summoning.summoned_prefab(),
            quantity: summoning.summoned_quantity(parameters),
            airborne: summoning.summons_airborne(),
        });
        Self {
            id: magic.id,
            name: magic.name.clone(),
            element: magic.element,
            kind: kind_of(&magic.name),
            class_name: class_name_of(&magic.name),
            summoning,
        }
    }
}

/// The `instanceof` questions the combo rules ask, answered by bean name: the `Magic` trait does
/// not expose the Java class. `overgrowth` extends `AbstractExplosionMagic` in Java, but
/// [`BotMagicKind`] has one value per magic, so it reports the seed spirit combo it is named for.
pub fn kind_of(bean_name: &str) -> BotMagicKind {
    match bean_name {
        "vine_toss" => BotMagicKind::VineToss,
        "overgrowth" => BotMagicKind::Overgrowth,
        "lightning_explosion"
        | "magma_explosion"
        | "razor_gale"
        | "tornado_strike"
        | "sand_storm"
        | "wind_explosion"
        | "shock_overload"
        | "water_explosion" => BotMagicKind::Explosion,
        _ => BotMagicKind::Other,
    }
}

/// `getClass().getSimpleName()`, rebuilt from the bean name (`vine_toss` -> `VineTossMagic`).
/// Only the bot's explanation strings read it.
pub fn class_name_of(bean_name: &str) -> String {
    let mut class_name: String = bean_name
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect();
    class_name.push_str("Magic");
    class_name
}

impl BotMagic for ParsedBotMagic {
    fn id(&self) -> i64 {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn element(&self) -> ElementType {
        self.element
    }

    fn kind(&self) -> BotMagicKind {
        self.kind
    }

    fn class_name(&self) -> &str {
        &self.class_name
    }

    fn summoning(&self) -> Option<SummonedBodies> {
        self.summoning
    }
}

pub struct ParsedBotMagicCatalog {
    magic_parser: Arc<DatabaseMagicParser>,
    parameters: Parameters,
    magics: RwLock<Option<Arc<Vec<Arc<ParsedBotMagic>>>>>,
}

impl ParsedBotMagicCatalog {
    pub fn new(magic_parser: Arc<DatabaseMagicParser>, parameters: Parameters) -> Self {
        Self {
            magic_parser,
            parameters,
            magics: RwLock::new(None),
        }
    }

    fn magics(&self) -> Arc<Vec<Arc<ParsedBotMagic>>> {
        if let Some(magics) = self
            .magics
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
        {
            return magics.clone();
        }
        let built: Arc<Vec<Arc<ParsedBotMagic>>> = Arc::new(
            self.magic_parser
                .get_all_magics()
                .iter()
                .map(|magic| Arc::new(ParsedBotMagic::from_bound(magic, &self.parameters)))
                .collect(),
        );
        // An empty parser (the magics table could not be read) is not cached, so the next call
        // tries again, as the parser itself does.
        if !built.is_empty() {
            *self
                .magics
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(built.clone());
        }
        built
    }
}

impl BotMagicCatalog for ParsedBotMagicCatalog {
    fn get_magic(&self, magic_id: i64) -> Option<Arc<dyn BotMagic>> {
        if magic_id <= INVALID_MAGIC_ID {
            return None;
        }
        self.magics()
            .iter()
            .find(|magic| magic.id == magic_id)
            .map(|magic| magic.clone() as Arc<dyn BotMagic>)
    }

    fn get_all_magics(&self) -> Vec<Arc<dyn BotMagic>> {
        self.magics()
            .iter()
            .map(|magic| magic.clone() as Arc<dyn BotMagic>)
            .collect()
    }
}

impl CacheInvalidation for ParsedBotMagicCatalog {
    fn invalidate_cache(&self) {
        *self
            .magics
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// `DatabaseMagicParser.invalidateCache()`.
pub struct MagicParserInvalidation(pub Arc<DatabaseMagicParser>);

impl CacheInvalidation for MagicParserInvalidation {
    fn invalidate_cache(&self) {
        self.0.invalidate_cache();
    }
}

/// `MagicMetadataService.invalidateCache()`, which also clears the tag repository.
pub struct MagicMetadataInvalidation(
    pub Arc<ac_sim::game::service::bot::magic_metadata_service::MagicMetadataService>,
);

impl CacheInvalidation for MagicMetadataInvalidation {
    fn invalidate_cache(&self) {
        self.0.invalidate_cache();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebuilds_the_java_class_name_from_the_bean_name() {
        assert_eq!(class_name_of("vine_toss"), "VineTossMagic");
        assert_eq!(class_name_of("fireball"), "FireballMagic");
    }

    #[test]
    fn answers_the_instanceof_questions_by_bean_name() {
        assert_eq!(kind_of("vine_toss"), BotMagicKind::VineToss);
        assert_eq!(kind_of("overgrowth"), BotMagicKind::Overgrowth);
        assert_eq!(kind_of("water_explosion"), BotMagicKind::Explosion);
        assert_eq!(kind_of("fireball"), BotMagicKind::Other);
    }
}
