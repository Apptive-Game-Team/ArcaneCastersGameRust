//! Port of `J/game/domain/object/component/mob/statemachine/attacker/PveGateKeeperMob.java`.

use std::rc::{Rc, Weak};

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::domain::pve::pve_objective_target::PveObjectiveTarget;

/// A PVE gate keeper: it stands where the scenario installed it, never moves and never attacks.
/// It only takes damage, and it counts as an objective once its hp is gone. Unlike a unit it
/// leaves no element field where it dies.
pub struct PveGateKeeperMob {
    mob: MobBase,
}

impl PveGateKeeperMob {
    pub fn new(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
        })
    }
}

impl Component for PveGateKeeperMob {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn start(&self) {}

    fn update(&self) {
        self.mob.update();
    }

    fn on_destroy(&self) {}

    crate::component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        PveObjectiveTarget
    );
}

impl Mob for PveGateKeeperMob {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }

    fn leaves_death_field(&self) -> bool {
        false
    }
}

impl PveObjectiveTarget for PveGateKeeperMob {
    fn is_terminal(&self) -> bool {
        self.game_object().is_destroyed() || Mob::get_hp(self) <= 0
    }
}

crate::impl_mob_damageable!(PveGateKeeperMob);
crate::impl_mob_traits!(PveGateKeeperMob, objective_target);
