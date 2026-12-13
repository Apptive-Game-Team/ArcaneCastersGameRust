//! Port of `J/game/domain/object/component/mob/simple/Totem.java`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::item::Item;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlImmune;
use crate::game::domain::object::component::mob::detector::target_relation::is_unit;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::{FrenzyImmune, SpeedHolder};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::dto::frame::{gauge_category::GaugeCategory, gauge_dto::GaugeDto};
use crate::game::util::combat_range;
use crate::game::util::interval_timer::IntervalTimer;

const CAPACITY: i32 = 600;
const CHARGE_PER_SECOND: i32 = 50;

struct HealingBattery {
    base: ComponentBase,
    stored: Cell<i32>,
}

impl Component for HealingBattery {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
    component_interfaces!(GaugeComponent);
}

impl GaugeComponent for HealingBattery {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: self.stored.get() as f32,
            max_value: CAPACITY as f32,
            category: GaugeCategory::Battery,
        }
    }
}

pub struct Totem {
    mob: MobBase,
    timer: RefCell<IntervalTimer>,
    battery: Rc<HealingBattery>,
    heal_limit: i32,
    heal_cooldown: f32,
    heal_range: f32,
}

impl Totem {
    pub fn install(
        game_object: &GameObject,
        max_hp: i32,
        damage: i32,
        attack_interval: f32,
        range: f32,
    ) {
        let battery = Rc::new(HealingBattery {
            base: ComponentBase::new(game_object),
            stored: Cell::new(CAPACITY * 30 / 100),
        });
        game_object.add_component_immediately(battery.clone());
        game_object.add_component_immediately(Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
            timer: RefCell::new(IntervalTimer::new()),
            battery,
            heal_limit: damage.saturating_neg().max(0),
            heal_cooldown: attack_interval,
            heal_range: range,
        }));
    }

    fn heal_target(&self, owner: &GameObject) -> Option<Rc<dyn Mob>> {
        if let Some(item) = owner.get_component::<Item>() {
            let carrier = item.get_parent()?;
            if !carrier.is_active()
                || carrier.is_dying()
                || carrier.get_master() != owner.get_master()
            {
                return None;
            }
            return carrier
                .get_component::<dyn Mob>()
                .filter(|mob| mob.get_hp() > 0 && mob.get_hp() < mob.get_max_hp());
        }
        self.game_context()
            .get_game_session_data()
            .game_objects_snapshot()
            .into_iter()
            .filter(|obj| {
                obj.is_active()
                    && !obj.is_dying()
                    && obj.get_master() == owner.get_master()
                    && combat_range::contains(owner, obj, self.heal_range as f64)
                    && is_unit(obj)
            })
            .filter_map(|obj| obj.get_component::<dyn Mob>())
            .filter(|mob| mob.get_hp() > 0 && mob.get_hp() < mob.get_max_hp())
            .min_by(|a, b| {
                (i64::from(a.get_hp()) * i64::from(b.get_max_hp()))
                    .cmp(&(i64::from(b.get_hp()) * i64::from(a.get_max_hp())))
            })
    }

    fn pulse(&self) {
        let owner = self.game_object();
        let previous = self.battery.stored.get();
        let available = (previous + CHARGE_PER_SECOND).min(CAPACITY);
        let target = self.heal_target(&owner);
        let mut spent = 0;
        if let Some(mob) = target {
            let before = mob.get_hp();
            let amount = available
                .min(self.heal_limit)
                .min(mob.get_max_hp() - before);
            mob.apply_damage(AttackInfo::new(-amount, ElementType::Nature).with_attacker(&owner));
            spent = (mob.get_hp() - before).clamp(0, amount);
        }
        self.battery.stored.set(available - spent);
        if spent > 0 {
            owner.set_status(Status::Attack);
        }
        if previous != self.battery.stored.get() {
            owner.apply_update();
        }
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
        let pulses = self
            .timer
            .borrow_mut()
            .advance(self.game_context().get_delta_time(), self.heal_cooldown);
        for _ in 0..pulses {
            self.pulse();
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
