//! Port of `J/game/domain/object/component/mob/simple/Totem.java`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlImmune;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::{FrenzyImmune, SpeedHolder};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::util::combat_range;
use crate::game::util::interval_timer::IntervalTimer;

pub struct Totem {
    mob: MobBase,
    timer: Cell<f32>,
    attack_info: AttackInfo,
    /// Java stores it and never reads it.
    #[allow(dead_code)]
    target_mask: i32,
    heal_cooldown: f32,
    heal_range: f32,
}

impl Totem {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        damage: i32,
        attack_interval: f32,
        range: f32,
        target_mask: i32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
            timer: Cell::new(0.0),
            attack_info: AttackInfo::new(damage, ElementType::Nature).with_attacker(game_object),
            target_mask,
            heal_cooldown: attack_interval,
            heal_range: range,
        })
    }
}

impl Component for Totem {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        game_object.draw_circle(
            Vector3::ZERO,
            combat_range::reach_from(&game_object, self.heal_range),
            GizmoCategory::AttackRange,
        );
    }

    fn update(&self) {
        self.mob.update();
        let context = self.game_context();
        let delta_time = context.get_delta_time();
        self.timer.set(self.timer.get() + delta_time);
        if self.timer.get() >= self.heal_cooldown {
            self.timer.set(IntervalTimer::carry_over(
                self.timer.get(),
                self.heal_cooldown,
                delta_time,
            ));
            let game_object = self.game_object();
            // heal circle prefab
            for object in context.get_game_session_data().game_objects_snapshot() {
                if !object.is_active()
                    || !combat_range::contains(&game_object, &object, self.heal_range as f64)
                {
                    continue;
                }
                if game_object.get_master() != object.get_master() {
                    continue;
                }
                if let Some(mob) = object.get_component::<dyn Mob>() {
                    mob.apply_damage(self.attack_info.clone());
                }
            }
            game_object.set_status(Status::Attack);
        }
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

impl Mob for Totem {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

impl FrenzyImmune for Totem {}
impl MindControlImmune for Totem {}

crate::impl_mob_damageable!(Totem);
crate::impl_mob_traits!(Totem);
