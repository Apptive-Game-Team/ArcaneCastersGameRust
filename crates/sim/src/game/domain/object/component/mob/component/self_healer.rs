//! Port of `J/game/domain/object/component/mob/component/SelfHealer.java`.

use std::rc::Rc;

use super::self_attacker::SelfAttacker;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;

/// A `SelfAttacker` whose hit is a negative amount of damage. Nothing in Java looks it up by
/// class, so it is not found as a `SelfAttacker`.
pub struct SelfHealer {
    parent: SelfAttacker,
}

impl SelfHealer {
    pub fn new(
        game_object: &GameObject,
        heal_amount: i32,
        heal_interval: f32,
        element_type: ElementType,
    ) -> Rc<Self> {
        Rc::new(Self {
            parent: SelfAttacker::build(
                game_object,
                AttackInfo::new(-heal_amount, element_type),
                heal_interval,
            ),
        })
    }
}

impl Component for SelfHealer {
    fn base(&self) -> &ComponentBase {
        self.parent.component_base()
    }

    fn start(&self) {
        self.parent.start();
    }

    fn update(&self) {
        self.parent.update();
    }
}
