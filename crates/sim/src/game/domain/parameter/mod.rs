// Ported from J/game/domain/parameter.
pub mod game_object_key;
pub mod game_object_parameters;
pub mod parameter_key;

pub use game_object_key::GameObjectKey;
pub use game_object_parameters::GameObjectParameters;
pub use parameter_key::ParameterKey;

pub(crate) const DEFAULT_SHOT_RANGE: f64 = 18.0;
