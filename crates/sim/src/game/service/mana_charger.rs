//! Port of `J/game/service/ManaCharger.java`.

use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::Parameters;
use crate::game::domain::player_data::PlayerData;
use crate::game::domain::stat::Stat;
use crate::game::util::interval_timer::IntervalTimer;

pub const MANA_CHARGE_INTERVAL: f32 = 0.25;
pub const DEFAULT_MANA_CHARGE_VALUE: i32 = 1;
const MANA_EPSILON: f64 = 1e-6;

/// Charges one player's mana. Java keeps `MAX_MANA` in a static that every instance overwrites
/// from the same parameter row; the port keeps it per instance.
#[derive(Debug, Clone)]
pub struct ManaCharger {
    max_mana: i32,
    mana_change_value: Stat,
    pending_mana: f64,
    charge_timer: IntervalTimer,
}

impl ManaCharger {
    /// Reads `player.max_mana`, as Java's `@PostConstruct initMaxMana` does. Panics when the row
    /// is missing.
    pub fn new(parameters: &Parameters) -> Self {
        let max_mana = parameters
            .object(GameObjectKey::Player)
            .int_value(ParameterKey::MaxMana);
        Self::with_max_mana(max_mana)
    }

    pub fn with_max_mana(max_mana: i32) -> Self {
        Self {
            max_mana,
            mana_change_value: Stat::new(DEFAULT_MANA_CHARGE_VALUE as f32),
            pending_mana: 0.0,
            charge_timer: IntervalTimer::new(),
        }
    }

    /// `MAX_MANA`
    pub fn max_mana(&self) -> i32 {
        self.max_mana
    }

    pub fn update_mana_charge(&mut self, delta_value: f32) {
        self.mana_change_value.add_percent(delta_value);
    }

    /// Called every frame to charge mana, once per `MANA_CHARGE_INTERVAL` of game time. Java also
    /// writes `player.mana` into the frame DTO here; `FrameDataSystem` writes the same value
    /// again right after, so the port leaves that to the caller.
    pub fn charge_mana(&mut self, player: &mut PlayerData, delta_time: f32) {
        let intervals = self.charge_timer.advance(delta_time, MANA_CHARGE_INTERVAL);
        for _ in 0..intervals {
            self.charge_available_mana(player);
        }
    }

    fn charge_available_mana(&mut self, player: &mut PlayerData) {
        let max_mana = self.max_mana;
        if player.mana >= max_mana {
            self.pending_mana = 0.0;
            return;
        }

        self.pending_mana += self.mana_change_value.total() as f64;
        let mana_to_add = (self.pending_mana + MANA_EPSILON).floor() as i32;
        let available_capacity = max_mana - player.mana;

        if mana_to_add >= available_capacity {
            player.add_mana(available_capacity, max_mana);
            self.pending_mana = 0.0;
            return;
        }

        if mana_to_add > 0 {
            player.add_mana(mana_to_add, max_mana);
            self.pending_mana -= mana_to_add as f64;
            if self.pending_mana < MANA_EPSILON {
                self.pending_mana = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_one_mana_per_quarter_second_up_to_the_max() {
        let mut charger = ManaCharger::with_max_mana(3);
        let mut player = PlayerData::new(ManaCharger::with_max_mana(3));
        for _ in 0..20 {
            charger.charge_mana(&mut player, 0.05);
        }
        assert_eq!(player.mana, 3);
    }

    #[test]
    fn fever_doubles_the_charge() {
        let mut charger = ManaCharger::with_max_mana(100);
        charger.update_mana_charge(1.0);
        let mut player = PlayerData::new(ManaCharger::with_max_mana(100));
        for _ in 0..20 {
            charger.charge_mana(&mut player, 0.05);
        }
        assert_eq!(player.mana, 8);
    }

    // ---- the rest of ManaChargerTest ----

    fn charge_intervals(charger: &mut ManaCharger, player: &mut PlayerData, count: usize) {
        for _ in 0..count {
            charger.charge_mana(player, MANA_CHARGE_INTERVAL);
        }
    }

    #[test]
    fn charges_the_default_one_mana_each_interval() {
        let mut charger = ManaCharger::with_max_mana(20);
        let mut player = PlayerData::new(ManaCharger::with_max_mana(20));
        charge_intervals(&mut charger, &mut player, 5);
        assert_eq!(player.mana, 5);
    }

    #[test]
    fn accumulates_mana_well_fractional_bonus_across_intervals() {
        let mut charger = ManaCharger::with_max_mana(20);
        let mut player = PlayerData::new(ManaCharger::with_max_mana(20));
        charger.update_mana_charge(0.8);
        charge_intervals(&mut charger, &mut player, 5);
        assert_eq!(player.mana, 9);
    }

    #[test]
    fn discards_fractional_mana_while_at_the_maximum() {
        let mut charger = ManaCharger::with_max_mana(20);
        let mut player = PlayerData::new(ManaCharger::with_max_mana(20));
        charger.update_mana_charge(0.8);
        charge_intervals(&mut charger, &mut player, 1);
        player.mana = 20;

        charger.charge_mana(&mut player, MANA_CHARGE_INTERVAL);
        player.mana = 0;
        charger.charge_mana(&mut player, MANA_CHARGE_INTERVAL);

        assert_eq!(player.mana, 1);
    }

    #[test]
    fn charges_the_same_mana_in_a_minute_at_any_tick_rate() {
        for tick_rate in [20, 60] {
            let mut charger = ManaCharger::with_max_mana(10_000);
            let mut player = PlayerData::new(ManaCharger::with_max_mana(10_000));
            let delta_time = 1.0 / tick_rate as f32;
            for _ in 0..60 * tick_rate {
                charger.charge_mana(&mut player, delta_time);
            }
            // One mana every 0.25 s.
            assert_eq!(player.mana, 240, "tick rate {tick_rate}");
        }
    }

    #[test]
    fn charges_the_first_mana_after_a_quarter_second() {
        for tick_rate in [20, 60] {
            let mut charger = ManaCharger::with_max_mana(20);
            let mut player = PlayerData::new(ManaCharger::with_max_mana(20));
            let delta_time = 1.0 / tick_rate as f32;
            for _ in 1..tick_rate / 4 {
                charger.charge_mana(&mut player, delta_time);
            }
            assert_eq!(player.mana, 0);
            charger.charge_mana(&mut player, delta_time);
            assert_eq!(player.mana, 1, "tick rate {tick_rate}");
        }
    }
}
