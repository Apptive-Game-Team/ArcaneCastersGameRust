//! Port of `J/game/domain/object/component/effect/EffectApplication.java`.

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::{Effect, Master};

/// One effect application together with the object that caused it.
///
/// Receivers that react differently depending on who sent the effect read the source from here,
/// for example a lightning summon that only overcharges from its own side. Carrying the extra
/// context in one object keeps the `on_receive` signatures from growing a parameter per question
/// a receiver might ask.
#[derive(Debug, Clone)]
pub struct EffectApplication {
    pub effect: Effect,
    pub source: Option<GameObjectRef>,
}

impl EffectApplication {
    pub fn new(effect: Effect, source: Option<GameObjectRef>) -> Self {
        Self { effect, source }
    }

    /// Neutral sources such as fields belong to no side, so they count as friendly to everyone.
    /// An unknown source is treated the same way, which keeps callers that have nothing to pass
    /// on the old behaviour.
    pub fn is_friendly(source: Option<&GameObject>, target: &GameObject) -> bool {
        match source {
            None => true,
            Some(source) => {
                source.get_master() == Master::None || source.get_master() == target.get_master()
            }
        }
    }

    pub fn is_friendly_to(&self, target: &GameObject) -> bool {
        Self::is_friendly(self.source.as_deref(), target)
    }
}
