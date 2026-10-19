//! What the bot needs from a magic and from the magic catalogue.
//!
//! Java hands the bot `Magic` objects and asks `instanceof` questions (`ObjectSummoningMagic`,
//! `VineTossMagic`, `OvergrowthMagic`, `AbstractExplosionMagic`) plus `getClass().getSimpleName()`
//! for its explanations. The magic base classes are ported by the loop track, so the bot depends
//! on these two narrow traits instead and the coordinator implements them for the real `Magic`
//! and `DatabaseMagicParser`.
//!
//! Both are `Send + Sync`: the brain runs on the bot executor thread. An implementation therefore
//! hands out plain data (an `Arc` to an immutable record built at startup), never an `Rc` into a
//! session.

use std::sync::Arc;

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// A magic as the bot holds it: shared, immutable, and safe to hand to the executor thread.
pub type MagicRef = Arc<dyn BotMagic>;

/// `DatabaseMagicParser.INVALID_MAGIC_ID`.
pub const INVALID_MAGIC_ID: i64 = 0;

/// Which of the magic classes the bot treats specially a magic is an instance of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotMagicKind {
    /// Any other magic.
    Other,
    /// `VineTossMagic`: combo with an allied `SeedSpirit`.
    VineToss,
    /// `OvergrowthMagic`: combo with an allied `SeedSpirit`. It is also an explosion; see
    /// [`BotMagic::is_explosion`].
    Overgrowth,
    /// `AbstractExplosionMagic` and its subclasses: combo against a cluster of enemy mobs.
    Explosion,
}

/// `ObjectSummoningMagic`: a magic that leaves lasting bodies on the field, and what it leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummonedBodies {
    /// `summonedPrefab()`.
    pub prefab: PrefabType,
    /// `summonedQuantity()`: how many bodies one cast puts down (Java's default is 1).
    pub quantity: i32,
    /// `summonsAirborne()`.
    pub airborne: bool,
}

/// The parts of Java's `Magic` the bot reads.
pub trait BotMagic: Send + Sync {
    /// `magic.id`: the `magics.id` row.
    fn id(&self) -> i64;

    /// `magic.name`: equals the bean name and `magics.name`, and is also the `game_objects.name`
    /// the cast reads `mana_cost`, `range`, `radius` and `damage` under.
    fn name(&self) -> &str;

    /// `magic.element`.
    fn element(&self) -> ElementType;

    /// The `instanceof` questions the combo rules ask.
    fn kind(&self) -> BotMagicKind;

    /// `magic instanceof AbstractExplosionMagic`. Separate from [`kind`](Self::kind) because
    /// `OvergrowthMagic` is both an explosion and a seed spirit combo magic.
    fn is_explosion(&self) -> bool {
        self.kind() == BotMagicKind::Explosion
    }

    /// `magic.getClass().getSimpleName()`, used only in the bot's explanation strings.
    fn class_name(&self) -> &str;

    /// `Some` when the magic implements `ObjectSummoningMagic`.
    fn summoning(&self) -> Option<SummonedBodies>;
}

/// The two `DatabaseMagicParser` calls the bot makes.
pub trait BotMagicCatalog: Send + Sync {
    /// `getMagic(id)`: `None` for an unknown id or `id <= INVALID_MAGIC_ID`.
    fn get_magic(&self, magic_id: i64) -> Option<Arc<dyn BotMagic>>;

    /// `getAllMagics()`: every magic that has both a magics row and an implementation.
    fn get_all_magics(&self) -> Vec<Arc<dyn BotMagic>>;
}
