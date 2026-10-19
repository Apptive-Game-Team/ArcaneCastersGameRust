//! Port of `J/bot/llm/UnitGuide.java`.

use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::util::java_math::max_f64;

use super::llm_answer::format_fixed;

const PREFAB_SUFFIX: &str = "_prefab";

/// What a unit type does, read from the same parameter rows the game runs on, in words a model
/// reads without the code. The database carries no description text for units, so the hp, hit
/// damage, attack interval, reach and speed are the description.
///
/// A prefab's parameters live on the game object named like its bean without the `_prefab`
/// suffix (`wind_spirit_prefab` reads `wind_spirit`). A type with no rows reads as zero
/// everywhere and is described as unknown rather than guessed.
pub struct UnitGuide {
    parameters: Parameters,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub hp: f64,
    pub damage: f64,
    pub attack_interval: f64,
    pub attack_range: f64,
    pub speed: f64,
    pub flying: bool,
    pub push_force: f64,
}

impl Stats {
    pub fn known(&self) -> bool {
        self.hp > 0.0 || self.damage > 0.0
    }

    pub fn damage_per_second(&self) -> f64 {
        if self.attack_interval > 0.0 {
            self.damage / self.attack_interval
        } else {
            self.damage
        }
    }

    /// Seconds until a unit this far from a base starts hitting it, or `None` when it does not
    /// move.
    pub fn seconds_to_reach(&self, distance: f64) -> Option<f64> {
        let gap = max_f64(0.0, distance - self.attack_range);
        if gap == 0.0 {
            return Some(0.0);
        }
        if self.speed > 0.0 {
            Some(gap / self.speed)
        } else {
            None
        }
    }
}

impl UnitGuide {
    pub fn new(parameters: Parameters) -> Self {
        Self { parameters }
    }

    pub fn stats(&self, unit_type: PrefabType) -> Stats {
        let object = object_name(unit_type);
        Stats {
            hp: self.value(object, "hp"),
            damage: self.value(object, "damage"),
            attack_interval: self.value(object, "attack_interval"),
            attack_range: self.value(object, "attack_range"),
            speed: self.value(object, "speed"),
            flying: self.value(object, "spawn_height") > 0.0,
            push_force: self.value(object, "push_force"),
        }
    }

    /// One line: "flying, 50 hp, hits for 300 every 3s (100 dps) at range 1.5, speed 1.5".
    pub fn describe(&self, unit_type: PrefabType) -> String {
        let stats = self.stats(unit_type);
        if !stats.known() {
            return "no stats known".to_string();
        }
        let mut text = String::new();
        text.push_str(if stats.flying { "flying" } else { "ground" });
        text.push_str(&format!(", {} hp", number(stats.hp)));
        if stats.damage > 0.0 {
            text.push_str(&format!(", hits for {}", number(stats.damage)));
            if stats.attack_interval > 0.0 {
                text.push_str(&format!(
                    " every {}s ({} dps)",
                    number(stats.attack_interval),
                    number(stats.damage_per_second())
                ));
            }
            if stats.attack_range > 0.0 {
                text.push_str(&format!(" at range {}", number(stats.attack_range)));
            }
        }
        if stats.speed > 0.0 {
            text.push_str(&format!(", speed {}", number(stats.speed)));
        } else {
            text.push_str(", does not move");
        }
        if stats.push_force > 0.0 {
            text.push_str(", pushes enemy units back");
        }
        text
    }

    /// The unit's numbers in words: whether it moves or stays put, how hard it hits and whether
    /// it pushes. "flies at speed 1.5; 50 hp; hits for 300 every 3s (100 dps) at range 1.5". What
    /// it attacks comes from the card text, not from here.
    pub fn role(&self, unit_type: PrefabType) -> String {
        let stats = self.stats(unit_type);
        if !stats.known() {
            return "no stats known".to_string();
        }
        let mut text = String::new();
        if stats.speed > 0.0 {
            // Only how it moves: what a unit goes after differs per unit (wind_spirit only dives
            // at flyers), and the card text says that.
            text.push_str(&format!(
                "{} at speed {}",
                if stats.flying { "flies" } else { "walks" },
                number(stats.speed)
            ));
        } else {
            text.push_str(
                "stays where it is placed and never moves, so it only acts on enemies that come to it",
            );
        }
        text.push_str(&format!("; {} hp", number(stats.hp)));
        if stats.damage > 0.0 {
            text.push_str(&format!("; hits for {}", number(stats.damage)));
            if stats.attack_interval > 0.0 {
                text.push_str(&format!(
                    " every {}s ({} dps)",
                    number(stats.attack_interval),
                    number(stats.damage_per_second())
                ));
            }
            if stats.attack_range > 0.0 {
                text.push_str(&format!(" at range {}", number(stats.attack_range)));
            }
        }
        if stats.push_force > 0.0 {
            text.push_str("; blows enemy units back");
        }
        text
    }

    /// How far from where it stands the unit acts: its attack range or its push reach,
    /// whichever is longer.
    pub fn reach(&self, unit_type: PrefabType) -> f64 {
        let object = object_name(unit_type);
        max_f64(
            self.value(object, "attack_range"),
            self.value(object, "push_range_x"),
        )
    }

    fn value(&self, object: &str, parameter: &str) -> f64 {
        self.parameters.get_value_or_default(object, parameter, 0.0)
    }
}

pub fn object_name(unit_type: PrefabType) -> &'static str {
    let bean = unit_type.get_bean_name();
    bean.strip_suffix(PREFAB_SUFFIX).unwrap_or(bean)
}

/// `Math.round(double)`: the nearest `long`, ties toward positive infinity, NaN as 0.
pub(crate) fn java_round(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    let floor = value.floor();
    // value - floor is exact for every double, so 0.49999999999999994 stays below one half.
    if value - floor >= 0.5 {
        (floor + 1.0) as i64
    } else {
        floor as i64
    }
}

/// `Math.round(value * 10.0) / 10.0`.
pub(crate) fn round1(value: f64) -> f64 {
    java_round(value * 10.0) as f64 / 10.0
}

/// `Math.round(value * 100.0) / 100.0`.
pub(crate) fn round2(value: f64) -> f64 {
    java_round(value * 100.0) as f64 / 100.0
}

/// One decimal at most: `5.1`, `13`, `-1.5`.
pub(crate) fn number(value: f64) -> String {
    let rounded = round1(value);
    if rounded == rounded.round_ties_even() {
        (rounded as i64).to_string()
    } else {
        format_fixed(rounded, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::test_support::ZeroDefaultParameters;

    fn guide() -> UnitGuide {
        UnitGuide::new(
            ZeroDefaultParameters::new()
                .with("wind_spirit", "hp", 50.0)
                .with("wind_spirit", "damage", 300.0)
                .with("wind_spirit", "attack_interval", 3.0)
                .with("wind_spirit", "attack_range", 1.5)
                .with("wind_spirit", "speed", 1.5)
                .with("wind_spirit", "spawn_height", 3.0)
                .build(),
        )
    }

    #[test]
    fn reads_the_game_object_named_like_the_prefab_without_its_suffix() {
        assert_eq!(object_name(PrefabType::WindSpirit), "wind_spirit");
    }

    #[test]
    fn describes_a_unit_from_its_parameters() {
        assert_eq!(
            guide().describe(PrefabType::WindSpirit),
            "flying, 50 hp, hits for 300 every 3s (100 dps) at range 1.5, speed 1.5"
        );
    }

    #[test]
    fn the_role_says_how_the_unit_moves_and_how_hard_it_hits() {
        assert_eq!(
            guide().role(PrefabType::WindSpirit),
            "flies at speed 1.5; 50 hp; hits for 300 every 3s (100 dps) at range 1.5"
        );
    }

    #[test]
    fn a_type_with_no_rows_is_unknown_rather_than_guessed() {
        assert_eq!(guide().describe(PrefabType::FireSlime), "no stats known");
    }

    #[test]
    fn seconds_to_reach_subtract_the_attack_range() {
        let stats = guide().stats(PrefabType::WindSpirit);

        assert_eq!(stats.seconds_to_reach(7.5), Some(4.0));
        assert_eq!(stats.seconds_to_reach(1.0), Some(0.0));
    }

    #[test]
    fn rounds_and_prints_numbers_as_java_does() {
        assert_eq!(java_round(0.49999999999999994), 0);
        assert_eq!(java_round(-2.5), -2);
        assert_eq!(java_round(2.5), 3);
        assert_eq!(number(5.0990195135927845), "5.1");
        assert_eq!(number(13.0), "13");
        assert_eq!(number(-1.5), "-1.5");
        assert_eq!(number(-0.04), "0");
        assert_eq!(round2(0.6851851851851851), 0.69);
    }
}
