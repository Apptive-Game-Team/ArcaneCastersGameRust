//! Port of `J/game/domain/bot/UnitCatalogue.java`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use tracing::debug;

use crate::game::domain::bot::bot_magic::{BotMagic, BotMagicCatalog};
use crate::game::domain::bot::bot_spell_stats::{BotSpellStats, UNKNOWN_MANA_COST};
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::domain::parameters::Parameters;
use crate::game::service::bot::tag_catalog;
use crate::game::util::panics::panic_message;

/// Seconds between attacks when a prefab has no `attack_interval` row.
pub const DEFAULT_ATTACK_INTERVAL: f64 = 1.0;

/// A unit whose attack reaches this far fights from behind the line rather than on it.
pub const RANGED_ATTACK_RANGE: f64 = 3.0;

/// Bounds on how much better or worse than average a summon may be judged per mana.
pub const MIN_RELATIVE_EFFICIENCY: f64 = 0.5;
pub const MAX_RELATIVE_EFFICIENCY: f64 = 2.0;

/// Bounds on how much one enemy may count as, in average summons.
pub const MIN_RELATIVE_THREAT: f64 = 0.25;
pub const MAX_RELATIVE_THREAT: f64 = 3.0;

/// How strong a unit is in a fight, read from the same prefab parameters its initializer reads.
///
/// Combat power is `sqrt(hp * dps)`: a unit is only as useful as the damage it deals for as long
/// as it survives, and the square root keeps a glass cannon and a wall of the same product level.
/// Every judgement is relative to the average summon in the catalogue, so the numbers stay on the
/// scale the rest of the scorer was tuned on and follow balance changes on their own.
///
/// A unit whose parameters say nothing about its fighting - a mana well, a totem, a prefab with no
/// damage row - is treated as exactly average. Guessing it weak or strong would let one missing row
/// push the bot towards or away from a whole family of cards.
pub struct UnitCatalogue {
    parameters: Parameters,
    average_power: f64,
    average_power_per_mana: f64,
    average_summon_cost: f64,
}

impl UnitCatalogue {
    pub fn new(
        magic_catalog: &dyn BotMagicCatalog,
        spell_stats: &BotSpellStats,
        parameters: Parameters,
    ) -> Self {
        let mut units = Self {
            parameters,
            average_power: 0.0,
            average_power_per_mana: 0.0,
            average_summon_cost: 0.0,
        };

        let mut power_sum = 0.0;
        let mut power_count = 0;
        let mut per_mana_sum = 0.0;
        let mut per_mana_count = 0;
        let mut cost_sum = 0.0;
        let mut cost_count = 0;
        // Java catches a RuntimeException around the whole read and keeps whatever was summed.
        let read = catch_unwind(AssertUnwindSafe(|| {
            for magic in magic_catalog.get_all_magics() {
                let Some(summoning) = magic.summoning() else {
                    continue;
                };
                let cost = spell_stats.mana_cost(magic.as_ref());
                if cost <= 0 || cost >= UNKNOWN_MANA_COST {
                    continue;
                }
                cost_sum += cost as f64;
                cost_count += 1;

                let power = units.power(summoning.prefab, units.max_hp(summoning.prefab));
                if power > 0.0 {
                    power_sum += power;
                    power_count += 1;
                    per_mana_sum += power * summoning.quantity.max(1) as f64 / cost as f64;
                    per_mana_count += 1;
                }
            }
        }));
        if let Err(payload) = read {
            debug!(
                "[UnitCatalogue] Could not read the summon catalogue; every unit counts as average: {}",
                panic_message(payload.as_ref())
            );
        }
        units.average_power = if power_count == 0 {
            0.0
        } else {
            power_sum / power_count as f64
        };
        units.average_power_per_mana = if per_mana_count == 0 {
            0.0
        } else {
            per_mana_sum / per_mana_count as f64
        };
        units.average_summon_cost = if cost_count == 0 {
            0.0
        } else {
            cost_sum / cost_count as f64
        };
        units
    }

    /// What the average summon costs, or 0 when nothing in the catalogue is priced.
    pub fn average_summon_cost(&self) -> f64 {
        self.average_summon_cost
    }

    /// How much combat power this summon buys per mana, against the catalogue's average. 1 is
    /// average, and anything the parameters cannot judge is average.
    pub fn relative_efficiency(&self, magic: &dyn BotMagic, cost: i32) -> f64 {
        let Some(summoning) = magic.summoning() else {
            return 1.0;
        };
        if cost <= 0 || self.average_power_per_mana <= 0.0 {
            return 1.0;
        }
        let power = self.power(summoning.prefab, self.max_hp(summoning.prefab));
        if power <= 0.0 {
            return 1.0;
        }
        let per_mana = power * summoning.quantity.max(1) as f64 / cost as f64;
        (per_mana / self.average_power_per_mana)
            .clamp(MIN_RELATIVE_EFFICIENCY, MAX_RELATIVE_EFFICIENCY)
    }

    /// How many average summons this object is worth in a fight, at the health it has left. The
    /// player core is not a fighter and counts as nothing here.
    pub fn relative_threat(&self, object: &BotVisibleObject) -> f64 {
        if object.r#type == PrefabType::Player {
            return 0.0;
        }
        if self.average_power <= 0.0 {
            return 1.0;
        }
        let power = self.power(object.r#type, object.hp as f64);
        if power <= 0.0 {
            return 1.0;
        }
        (power / self.average_power).clamp(MIN_RELATIVE_THREAT, MAX_RELATIVE_THREAT)
    }

    /// Whether this summon's unit attacks from range, and so belongs behind the line.
    pub fn summons_ranged(&self, magic: &dyn BotMagic) -> bool {
        let Some(summoning) = magic.summoning() else {
            return false;
        };
        self.prefab_value(summoning.prefab, ParameterKey::AttackRange) >= RANGED_ATTACK_RANGE
    }

    fn power(&self, prefab_type: PrefabType, hp: f64) -> f64 {
        let damage = self.prefab_value(prefab_type, ParameterKey::Damage);
        if hp <= 0.0 || damage <= 0.0 {
            return 0.0;
        }
        let interval = self.prefab_value(prefab_type, ParameterKey::AttackInterval);
        let dps = damage
            / if interval > 0.0 {
                interval
            } else {
                DEFAULT_ATTACK_INTERVAL
            };
        (hp * dps).sqrt()
    }

    fn max_hp(&self, prefab_type: PrefabType) -> f64 {
        self.prefab_value(prefab_type, ParameterKey::Hp)
    }

    fn prefab_value(&self, prefab_type: PrefabType, key: ParameterKey) -> f64 {
        self.parameters.get_value_or_default(
            tag_catalog::to_game_object_name(prefab_type),
            key,
            0.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::bot::bot_spell_stats::test_support::{TestCatalog, TestMagic};
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::Master;

    // fire_spirit: power sqrt(10 * 10) = 10, one body for 5 mana -> 2 per mana.
    // water_slime: power sqrt(40 * 10) = 20, one body for 5 mana -> 4 per mana.
    fn weak() -> TestMagic {
        TestMagic::summon(1, "weak", PrefabType::FireSpirit, 1)
    }

    fn strong() -> TestMagic {
        TestMagic::summon(2, "strong", PrefabType::WaterSlime, 1)
    }

    fn base_values() -> MapParameterSource {
        MapParameterSource::new()
            .with("weak", "mana_cost", 5.0)
            .with("strong", "mana_cost", 5.0)
            .with("fire_spirit", "hp", 10.0)
            .with("fire_spirit", "damage", 10.0)
            .with("water_slime", "hp", 40.0)
            .with("water_slime", "damage", 10.0)
    }

    fn catalogue_with(values: MapParameterSource) -> UnitCatalogue {
        let parameters = Parameters::new(Arc::new(values));
        let catalog = TestCatalog::new(vec![weak(), strong()]);
        UnitCatalogue::new(
            &catalog,
            &BotSpellStats::new(parameters.clone()),
            parameters,
        )
    }

    fn catalogue() -> UnitCatalogue {
        catalogue_with(base_values())
    }

    fn visible(prefab: PrefabType, hp: i32) -> BotVisibleObject {
        BotVisibleObject {
            id: 9,
            master: Master::RightPlayer,
            r#type: prefab,
            position: Vector3::new(5.0, 0.0, 5.0),
            hp,
            mob: true,
            targetable: true,
        }
    }

    #[test]
    fn ranks_summons_by_combat_power_per_mana() {
        let units = catalogue();

        assert!(units.relative_efficiency(&strong(), 5) > 1.0);
        assert!(units.relative_efficiency(&weak(), 5) < 1.0);
        assert_eq!(units.average_summon_cost(), 5.0);
    }

    // 파라미터가 아무것도 말해 주지 않는 유닛은 평균으로 본다. 약하다고 추측하면 그 카드군 전체를
    // 피하게 되고, 강하다고 추측하면 반대가 된다.
    #[test]
    fn a_unit_the_parameters_cannot_judge_is_average() {
        let units = catalogue();
        let unknown = TestMagic::summon(3, "unknown", PrefabType::SeedSpirit, 1);

        assert_eq!(units.relative_efficiency(&unknown, 5), 1.0);
        assert_eq!(
            units.relative_threat(&visible(PrefabType::SeedSpirit, 10)),
            1.0
        );
    }

    #[test]
    fn a_wounded_enemy_threatens_less_than_a_fresh_one() {
        let units = catalogue();

        assert!(
            units.relative_threat(&visible(PrefabType::WaterSlime, 10))
                < units.relative_threat(&visible(PrefabType::WaterSlime, 40))
        );
    }

    #[test]
    fn the_enemy_player_is_not_a_fighter() {
        assert_eq!(
            catalogue().relative_threat(&visible(PrefabType::Player, 100)),
            0.0
        );
    }

    #[test]
    fn reads_range_from_the_summoned_prefab() {
        let units = catalogue_with(base_values().with(
            "water_slime",
            "attack_range",
            RANGED_ATTACK_RANGE + 1.0,
        ));

        assert!(units.summons_ranged(&strong()));
        assert!(!units.summons_ranged(&weak()));
    }
}
