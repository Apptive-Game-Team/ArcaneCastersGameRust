//! Port of `J/game/domain/object/component/mob/simple/PlayerHealthComponent.java`.

use std::rc::{Rc, Weak};

use tracing::warn;

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::{self, Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::{
    FrenzyImmune, PlayerHealth, SpeedHolder,
};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Master;

/// `getGameContext().setLoser(master)`. `ResultChecker` belongs to the loop track; until the
/// context has `set_loser`, the session setup registers this service with
/// `ctx.insert_service(Rc::new(LoserSink(Box::new(..))))` and `onDeath` reports through it.
pub struct LoserSink(pub Box<dyn Fn(Master)>);

pub struct PlayerHealthComponent {
    mob: MobBase,
    master: Master,
}

impl PlayerHealthComponent {
    pub fn new(game_object: &GameObject, max_health: i32) -> Rc<Self> {
        let master = game_object.get_master();
        let component = Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_health, 0.0),
            master,
        });
        // Java throws a NullPointerException for any other master; the port keeps the hp unset.
        component.write_player_hp(max_health);
        component
    }

    /// `playerData.hp = hp`, for the side this object belongs to.
    fn write_player_hp(&self, hp: i32) {
        let context = self.mob.component_base().game_context();
        let session_data = context.get_game_session_data();
        match self.master {
            Master::LeftPlayer => session_data.left_player_data.borrow_mut().hp = hp,
            Master::RightPlayer => session_data.right_player_data.borrow_mut().hp = hp,
            _ => {}
        }
    }
}

impl Component for PlayerHealthComponent {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn update(&self) {
        self.mob.update();
    }

    component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        PlayerHealth,
        FrenzyImmune
    );
}

impl Mob for PlayerHealthComponent {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn apply_damage(&self, attack_info: AttackInfo) {
        mob::apply_damage(&self.mob, attack_info);
        self.write_player_hp(self.mob.hp());
    }

    fn on_death(&self) {
        let context = self.mob.component_base().game_context();
        match context.service::<LoserSink>() {
            Some(sink) => (sink.0)(self.game_object().get_master()),
            None => warn!("[PlayerHealth] no LoserSink registered; loser not reported"),
        }
    }
}

impl PlayerHealth for PlayerHealthComponent {}
impl FrenzyImmune for PlayerHealthComponent {}

crate::impl_mob_damageable!(PlayerHealthComponent);
crate::impl_mob_traits!(PlayerHealthComponent);
