//! Port of `J/game/domain/object/component/mob/simple/ManaWellMob.java`.

use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlImmune;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::{FrenzyImmune, SpeedHolder};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;

const DELTA_VALUE: f32 = 0.8;

pub struct ManaWellMob {
    mob: MobBase,
}

impl ManaWellMob {
    pub fn new(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
        })
    }

    /// `getPlayerData(master).manaCharger.updateManaCharge(delta)`. Java throws a
    /// `NullPointerException` for a master without player data.
    fn update_mana_charge(&self, delta_value: f32) {
        let context = self.game_context();
        let master = self.game_object().get_master();
        context
            .get_game_session_data()
            .get_player_data(master)
            .expect("mana well has no player data")
            .borrow_mut()
            .mana_charger
            .update_mana_charge(delta_value);
    }
}

impl Component for ManaWellMob {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn start(&self) {
        self.update_mana_charge(DELTA_VALUE);
    }

    fn update(&self) {
        self.mob.update();
    }

    fn on_destroy(&self) {
        self.update_mana_charge(-DELTA_VALUE);
    }

    component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        FrenzyImmune,
        MindControlImmune,
    );
}

impl Mob for ManaWellMob {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

impl FrenzyImmune for ManaWellMob {}
impl MindControlImmune for ManaWellMob {}

crate::impl_mob_damageable!(ManaWellMob);
crate::impl_mob_traits!(ManaWellMob);
