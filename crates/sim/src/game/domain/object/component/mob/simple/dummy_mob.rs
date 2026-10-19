//! Port of `J/game/domain/object/component/mob/simple/DummyMob.java`.

use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;

pub struct DummyMob {
    mob: MobBase,
}

impl DummyMob {
    pub fn new(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
        })
    }
}

impl Component for DummyMob {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn update(&self) {
        self.mob.update();
    }

    component_interfaces!(Mob, Damageable, SpeedHolder, GaugeComponent, PveHealthMob);
}

impl Mob for DummyMob {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(DummyMob);
crate::impl_mob_traits!(DummyMob);
