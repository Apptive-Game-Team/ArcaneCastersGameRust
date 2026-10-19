//! Port of `J/playground/PlaygroundImmunity.java`: a side's units ignore damage while that side's
//! immunity is on. Healing (a non-positive hit) still lands.

use std::rc::Rc;
use std::sync::Arc;

use ac_sim::component_interfaces;
use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::object::component::component::{Component, ComponentBase};
use ac_sim::game::domain::object::component::damage_immunity::DamageImmunity;
use ac_sim::game::domain::object::game_object::GameObject;

use super::playground_loop::PlaygroundState;

pub struct PlaygroundImmunity {
    base: ComponentBase,
    state: Arc<PlaygroundState>,
}

impl PlaygroundImmunity {
    pub fn new(game_object: &GameObject, state: Arc<PlaygroundState>) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            state,
        })
    }
}

impl DamageImmunity for PlaygroundImmunity {
    // The object's current master is read on every hit, so a converted unit follows its new side.
    fn is_immune_to(&self, attack_info: &AttackInfo) -> bool {
        attack_info.get_damage() > 0 && self.state.is_immune(self.game_object().get_master())
    }
}

impl Component for PlaygroundImmunity {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(DamageImmunity);
}
