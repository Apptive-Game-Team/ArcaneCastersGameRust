//! Port of `J/game/domain/object/component/effect/statuseffect/ShockStatusEffect.java`.

use std::rc::Rc;

use super::stun_status_effect::StunStatusEffect;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;

/// Java: `class ShockStatusEffect extends StunStatusEffect` with the shock visual effect and
/// nothing else. It is a `StunStatusEffect` here, so `instanceof StunStatusEffect` holds.
pub struct ShockStatusEffect;

impl ShockStatusEffect {
    // mirrors the Java constructor of a subclass that is folded into its parent type
    #[allow(clippy::new_ret_no_self)]
    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<StunStatusEffect> {
        StunStatusEffect::new(owner, duration, key, Effect::Shock)
    }
}
