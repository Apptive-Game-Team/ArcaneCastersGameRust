//! Port of `J/game/domain/object/component/mob/PveShieldComponent.java`.
//!
//! Makes a PVE scenario installer immune to damage while `shield_up` says so. `shield_up` is asked
//! on every damage attempt, so a source installed later raises the shield and a destroyed source
//! drops it with no event in between. While the shield is up the object shows the Bubble effect,
//! which the client already loads from `Prefabs/Effects/Bubble`.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damage_immunity::DamageImmunity;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;

const SHIELD_EFFECT: Effect = Effect::Bubble;

pub struct PveShieldComponent {
    base: ComponentBase,
    shield_up: Rc<dyn Fn() -> bool>,
    showing: Cell<bool>,
}

impl PveShieldComponent {
    pub fn new(game_object: &GameObject, shield_up: Rc<dyn Fn() -> bool>) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            shield_up,
            showing: Cell::new(false),
        })
    }

    pub fn is_shield_up(&self) -> bool {
        (self.shield_up)()
    }

    fn sync_effect(&self) {
        let up = self.is_shield_up();
        if up == self.showing.get() {
            return;
        }
        self.showing.set(up);
        if up {
            self.game_object().add_effect(SHIELD_EFFECT);
        } else {
            self.game_object().remove_effect(SHIELD_EFFECT);
        }
    }
}

impl DamageImmunity for PveShieldComponent {
    fn is_immune_to(&self, attack_info: &AttackInfo) -> bool {
        attack_info.get_damage() > 0 && self.is_shield_up()
    }
}

impl Component for PveShieldComponent {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.sync_effect();
    }

    fn update(&self) {
        self.sync_effect();
    }

    fn on_destroy(&self) {
        if self.showing.get() {
            self.game_object().remove_effect(SHIELD_EFFECT);
            self.showing.set(false);
        }
    }

    component_interfaces!(DamageImmunity);
}
