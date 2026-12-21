//! Port of `J/game/domain/parameter/GameObjectParameters.java`.

use super::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::Parameters;

/// The parameters of one game object row. `Parameters::object` hands it out.
#[derive(Clone, Copy)]
pub struct GameObjectParameters<'a> {
    game_object_key: GameObjectKey,
    parameters: &'a Parameters,
}

impl<'a> GameObjectParameters<'a> {
    pub fn new(game_object_key: GameObjectKey, parameters: &'a Parameters) -> Self {
        Self {
            game_object_key,
            parameters,
        }
    }

    /// Panics when the row is missing, as Java throws `IllegalArgumentException`.
    pub fn double_value(&self, parameter_key: ParameterKey) -> f64 {
        self.parameters
            .get_value(self.game_object_key, parameter_key)
    }

    pub fn int_value(&self, parameter_key: ParameterKey) -> i32 {
        let value = self.double_value(parameter_key) as i32;
        self.parameters.validate_int_value(parameter_key, value)
    }

    pub fn int_value_or_default(&self, parameter_key: ParameterKey, default_value: i32) -> i32 {
        let value = self.parameters.get_value_or_default(
            self.game_object_key,
            parameter_key,
            default_value as f64,
        ) as i32;
        self.parameters.validate_int_value(parameter_key, value)
    }

    pub fn long_value(&self, parameter_key: ParameterKey) -> i64 {
        self.double_value(parameter_key) as i64
    }

    pub fn spawn_height_or(&self, fallback: f32) -> f32 {
        let height = self.parameters.get_value_or_default(
            self.game_object_key,
            ParameterKey::SpawnHeight,
            f64::from(fallback),
        ) as f32;
        if height.is_finite() && height >= 0.0 {
            height
        } else {
            fallback
        }
    }

    pub fn shot_range(&self) -> f32 {
        self.parameters.get_value_or_default(
            self.game_object_key,
            ParameterKey::Range,
            super::DEFAULT_SHOT_RANGE,
        ) as f32
    }

    pub fn float_value(&self, parameter_key: ParameterKey) -> f32 {
        self.double_value(parameter_key) as f32
    }
}
