//! Port of `J/game/domain/object/component/effect/EffectImmuneChart.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;

/// The elements that make an object immune to an effect.
fn element_immunity(effect: Effect) -> &'static [ElementType] {
    match effect {
        Effect::Burn => &[ElementType::Fire],
        Effect::Wet => &[ElementType::Water],
        Effect::Shock => &[ElementType::Lightning],
        Effect::Snared => &[ElementType::Nature],
        _ => &[],
    }
}

pub fn is_immune_to(game_object: &GameObject, effect: Effect) -> bool {
    element_immunity(effect)
        .iter()
        .any(|blocker| game_object.get_element().has(*blocker))
}
