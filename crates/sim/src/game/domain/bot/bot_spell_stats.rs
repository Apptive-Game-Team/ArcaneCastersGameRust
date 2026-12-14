//! Port of `J/game/domain/bot/BotSpellStats.java`.

use crate::game::domain::bot::bot_magic::BotMagic;
use crate::game::domain::parameters::Parameters;

/// Charged when a magic has no `mana_cost` row. Deliberately unaffordable so a card with unknown
/// pricing is skipped instead of being cast and rejected by the input handler.
pub const UNKNOWN_MANA_COST: i32 = 9_999;

/// Used when a magic has no `damage` row, so blast scoring still ranks by coverage.
pub const UNKNOWN_DAMAGE: f64 = 8.0;

/// Used when a magic has no `radius` row (for example a summon).
pub const UNKNOWN_BLAST_RADIUS: f64 = 0.5;

/// Gameplay parameters the bot needs to evaluate one magic card before casting it.
///
/// A card is one magic, so mana cost is exactly what `MagicInputHandler` charges. Damage and
/// radius are still an approximation: they are read from the same parameter row the cast reads,
/// which does not describe every object the spell eventually spawns.
#[derive(Clone)]
pub struct BotSpellStats {
    parameters: Parameters,
}

impl BotSpellStats {
    pub fn new(parameters: Parameters) -> Self {
        Self { parameters }
    }

    /// Mana the cast costs, matching what the input handler charges.
    pub fn mana_cost(&self, magic: &dyn BotMagic) -> i32 {
        self.parameters
            .get_value_or_default(key(magic), "mana_cost", UNKNOWN_MANA_COST as f64) as i32
    }

    /// Maximum distance from the caster the target position may be.
    pub fn cast_range(&self, magic: &dyn BotMagic) -> f64 {
        use crate::game::domain::magic::implement::shoot::is_ranged_shot;
        use crate::game::domain::parameter::DEFAULT_SHOT_RANGE;
        let default = if is_ranged_shot(key(magic)) {
            DEFAULT_SHOT_RANGE
        } else {
            0.0
        };
        self.parameters
            .get_value_or_default(key(magic), "range", default)
    }

    /// Radius around the target position that the spell is expected to cover.
    pub fn blast_radius(&self, magic: &dyn BotMagic) -> f64 {
        self.parameters
            .get_value_or_default(key(magic), "radius", UNKNOWN_BLAST_RADIUS)
    }

    /// Expected damage applied to each covered target.
    pub fn damage_per_target(&self, magic: &dyn BotMagic) -> f64 {
        let damage = self
            .parameters
            .get_value_or_default(key(magic), "damage", UNKNOWN_DAMAGE);
        if damage > 0.0 { damage } else { UNKNOWN_DAMAGE }
    }

    /// Damage per target exactly as the parameters state it, or 0 when they state none. For
    /// decisions that must not rest on [`UNKNOWN_DAMAGE`]'s guess.
    pub fn stated_damage(&self, magic: &dyn BotMagic) -> f64 {
        // Math.max(0.0, x): NaN stays NaN in Java; f64::max would drop it.
        let damage = self
            .parameters
            .get_value_or_default(key(magic), "damage", 0.0);
        if damage.is_nan() {
            damage
        } else {
            damage.max(0.0)
        }
    }
}

// The same key MagicInputHandler reads the cast with, so the bot never prices a cast differently
// from the handler that charges it.
fn key(magic: &dyn BotMagic) -> &str {
    magic.name()
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::Arc;

    use crate::game::domain::bot::bot_magic::{
        BotMagic, BotMagicCatalog, BotMagicKind, MagicRef, SummonedBodies,
    };
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    /// A configurable magic standing in for the real `Magic` classes in bot tests.
    pub struct TestMagic {
        pub id: i64,
        pub name: String,
        pub kind: BotMagicKind,
        pub class_name: String,
        pub summoning: Option<SummonedBodies>,
    }

    impl TestMagic {
        /// A magic that leaves nothing standing: the brain scores it against a target.
        pub fn offensive(id: i64, name: &str) -> Self {
            Self {
                id,
                name: name.to_string(),
                kind: BotMagicKind::Other,
                class_name: "TestOffensive".to_string(),
                summoning: None,
            }
        }

        /// A magic that puts bodies on the field, which is what `BoardValue` prices.
        pub fn summon(id: i64, name: &str, prefab: PrefabType, quantity: i32) -> Self {
            Self {
                summoning: Some(SummonedBodies {
                    prefab,
                    quantity,
                    airborne: false,
                }),
                class_name: "TestSummon".to_string(),
                ..Self::offensive(id, name)
            }
        }

        pub fn of_kind(id: i64, name: &str, kind: BotMagicKind, class_name: &str) -> Self {
            Self {
                kind,
                class_name: class_name.to_string(),
                ..Self::offensive(id, name)
            }
        }
    }

    /// A catalogue that knows exactly the given magics, by id, and lists them in that order
    /// (Java's mocked `DatabaseMagicParser` with `getMagic` and `getAllMagics` stubbed).
    pub struct TestCatalog {
        magics: Vec<MagicRef>,
    }

    impl TestCatalog {
        pub fn new(magics: Vec<TestMagic>) -> Self {
            Self {
                magics: magics
                    .into_iter()
                    .map(|magic| Arc::new(magic) as MagicRef)
                    .collect(),
            }
        }
    }

    impl BotMagicCatalog for TestCatalog {
        fn get_magic(&self, magic_id: i64) -> Option<MagicRef> {
            self.magics
                .iter()
                .find(|magic| magic.id() == magic_id)
                .cloned()
        }

        fn get_all_magics(&self) -> Vec<MagicRef> {
            self.magics.clone()
        }
    }

    impl BotMagic for TestMagic {
        fn id(&self) -> i64 {
            self.id
        }
        fn name(&self) -> &str {
            &self.name
        }
        fn element(&self) -> ElementType {
            ElementType::None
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
}

#[cfg(test)]
mod tests {
    use super::test_support::TestMagic;
    use super::*;
    use crate::game::domain::parameters::MapParameterSource;
    use std::sync::Arc;

    // Every value is read under the magic's own name, which is the key MagicInputHandler charges
    // the cast with, so the bot never prices a cast differently from the handler.
    fn stats(source: MapParameterSource) -> BotSpellStats {
        BotSpellStats::new(Parameters::new(Arc::new(source)))
    }

    #[test]
    fn charges_one_cast_read_under_the_magic_name() {
        let stats = stats(MapParameterSource::new().with("leafair", "mana_cost", 20.0));

        assert_eq!(stats.mana_cost(&TestMagic::offensive(1, "leafair")), 20);
    }

    #[test]
    fn treats_an_unpriced_magic_as_unaffordable() {
        let stats = stats(MapParameterSource::new());

        assert_eq!(
            stats.mana_cost(&TestMagic::offensive(1, "leafair")),
            UNKNOWN_MANA_COST
        );
    }

    #[test]
    fn reads_cast_range_from_the_magic() {
        let stats = stats(MapParameterSource::new().with("razor_gale", "range", 9.0));

        assert_eq!(
            stats.cast_range(&TestMagic::offensive(1, "razor_gale")),
            9.0
        );
    }

    #[test]
    fn falls_back_to_neutral_damage_when_the_magic_has_no_damage_row() {
        let stats = stats(MapParameterSource::new());

        assert_eq!(
            stats.damage_per_target(&TestMagic::offensive(1, "zap_mouse")),
            UNKNOWN_DAMAGE
        );
    }
}
