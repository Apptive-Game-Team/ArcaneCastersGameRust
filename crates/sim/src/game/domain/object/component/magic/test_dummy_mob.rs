//! `J/.../component/mob/simple/DummyMob.java`, which the Java magic tests use as a target with
//! hit points: a `Mob` that destroys its object when it dies.

use std::rc::Rc;

use super::provisional_mob::ProvisionalMob;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;

pub(crate) struct DummyMob {
    base: ComponentBase,
    mob: ProvisionalMob,
}

impl DummyMob {
    pub fn new(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            mob: ProvisionalMob::new(max_hp, 0.0),
        })
    }

    pub fn get_hp(&self) -> i32 {
        self.mob.get_hp()
    }
}

impl Mob for DummyMob {
    fn apply_damage(&self, attack_info: AttackInfo) {
        self.mob.apply_damage(&self.game_object(), attack_info, || {
            self.game_object().destroy()
        });
    }
}

impl Damageable for DummyMob {
    fn on_damaged(&self, attack_info: AttackInfo) {
        self.mob.on_damaged(&self.game_object(), attack_info, || {
            self.game_object().destroy()
        });
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.mob.on_damaged_with_delay(attack_info, delay);
    }
}

impl Component for DummyMob {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Mob, Damageable);
}
