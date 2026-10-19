//! Port of `J/game/domain/object/component/mob/MovementSpeedTracker.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;

/// Speed is measured over this much game time, three frames at 20 FPS. The epsilon keeps three
/// float steps of 0.05 s from falling just short of the window.
const SAMPLE_SECONDS: f32 = 0.15;
const SAMPLE_EPSILON_SECONDS: f32 = 1e-4;

fn is_charge_effect(effect: Effect) -> bool {
    matches!(
        effect,
        Effect::StormStagCharge2 | Effect::StormStagCharge3 | Effect::StormStagCharge4
    )
}

pub struct MovementSpeedTracker {
    base: ComponentBase,
    max_speed: f32,
    sample_position: Cell<Vector3>,
    elapsed_seconds: Cell<f32>,
    tier: Cell<i32>,
    tracking: Cell<bool>,
}

impl MovementSpeedTracker {
    pub fn new(game_object: &GameObject, max_speed: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            max_speed,
            sample_position: Cell::new(Vector3::ZERO),
            elapsed_seconds: Cell::new(0.0),
            tier: Cell::new(1),
            tracking: Cell::new(false),
        })
    }

    pub fn begin(&self) {
        self.reset();
        self.tracking.set(true);
    }

    pub fn reset(&self) {
        self.tracking.set(false);
        self.elapsed_seconds.set(0.0);
        let game_object = self.game_object();
        self.sample_position.set(game_object.get_position());
        self.tier.set(1);
        game_object.remove_effects(is_charge_effect);
    }

    pub fn get_tier(&self) -> i32 {
        self.tier.get()
    }

    pub fn tier_for(current_speed: f32, max_speed: f32) -> i32 {
        if max_speed <= 0.0 {
            return 1;
        }
        let percentage = current_speed / max_speed * 100.0;
        if percentage >= 100.0 {
            return 4;
        }
        if percentage >= 60.0 {
            return 3;
        }
        if percentage >= 30.0 {
            return 2;
        }
        1
    }

    fn update_tier(&self, next_tier: i32) {
        if self.tier.get() == next_tier {
            return;
        }
        self.tier.set(next_tier);
        let game_object = self.game_object();
        game_object.remove_effects(is_charge_effect);
        match next_tier {
            2 => game_object.add_effect(Effect::StormStagCharge2),
            3 => game_object.add_effect(Effect::StormStagCharge3),
            4 => game_object.add_effect(Effect::StormStagCharge4),
            _ => {}
        }
    }
}

impl Component for MovementSpeedTracker {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.sample_position.set(self.game_object().get_position());
    }

    fn update(&self) {
        if !self.tracking.get() {
            return;
        }

        let elapsed = self.elapsed_seconds.get() + self.game_context().get_delta_time();
        self.elapsed_seconds.set(elapsed);
        if elapsed + SAMPLE_EPSILON_SECONDS < SAMPLE_SECONDS {
            return;
        }

        let position = self.game_object().get_position();
        let distance = self
            .sample_position
            .get()
            .grounded()
            .distance(position.grounded());
        let measured_speed = (distance / elapsed as f64) as f32;
        self.update_tier(Self::tier_for(measured_speed, self.max_speed));
        self.sample_position.set(position);
        self.elapsed_seconds.set(0.0);
    }

    fn on_destroy(&self) {
        self.game_object().remove_effects(is_charge_effect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_SPEED: f32 = 10.0;

    #[test]
    fn maps_speed_percentage_to_charge_tier() {
        assert_eq!(MovementSpeedTracker::tier_for(0.0, MAX_SPEED), 1);
        assert_eq!(MovementSpeedTracker::tier_for(2.99, MAX_SPEED), 1);
        assert_eq!(MovementSpeedTracker::tier_for(3.0, MAX_SPEED), 2);
        assert_eq!(MovementSpeedTracker::tier_for(5.99, MAX_SPEED), 2);
        assert_eq!(MovementSpeedTracker::tier_for(6.0, MAX_SPEED), 3);
        assert_eq!(MovementSpeedTracker::tier_for(9.99, MAX_SPEED), 3);
        assert_eq!(MovementSpeedTracker::tier_for(10.0, MAX_SPEED), 4);
    }

    #[test]
    fn stays_at_first_tier_when_max_speed_is_invalid() {
        assert_eq!(MovementSpeedTracker::tier_for(10.0, 0.0), 1);
    }
}
