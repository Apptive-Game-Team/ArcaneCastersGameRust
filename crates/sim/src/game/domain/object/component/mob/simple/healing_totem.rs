//! Battery-backed healing shared by the life tree and the carried healing totem.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damage_immunity::DamageImmunity;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::item::Item;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlImmune;
use crate::game::domain::object::component::mob::detector::target_relation::is_unit;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection::create_projection;
use crate::game::domain::object::component::mob_status_hooks::{FrenzyImmune, SpeedHolder};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectParameters, ParameterKey};
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::dto::frame::{gauge_category::GaugeCategory, gauge_dto::GaugeDto};
use crate::game::util::combat_range;

struct HealingBattery {
    base: ComponentBase,
    stored: Cell<i32>,
    capacity: i32,
    charge_per_second: i32,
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
            max_value: self.capacity as f32,
            category: GaugeCategory::Battery,
        }
    }
}

pub struct HealingTotem {
    mob: MobBase,
    elapsed: Cell<f64>,
    next_charge: Cell<f64>,
    next_heal: Cell<f64>,
    battery: Rc<HealingBattery>,
    heal_limit: i32,
    heal_cooldown: f32,
    heal_range: f32,
}

impl HealingTotem {
    pub fn install(game_object: &GameObject, p: GameObjectParameters<'_>) {
        let max_hp = p.int_value(ParameterKey::Hp);
        let damage = p.int_value(ParameterKey::Damage);
        let attack_interval = p.float_value(ParameterKey::AttackInterval);
        assert!(attack_interval > 0.0);
        let range = p.float_value(ParameterKey::EffectRadius);
        // Older balance snapshots predate the battery parameters.
        let capacity = p
            .int_value_or_default(ParameterKey::BatteryCapacity, 600)
            .max(1);
        let initial_percent = p
            .int_value_or_default(ParameterKey::BatteryInitialPercent, 30)
            .clamp(0, 100);
        let charge_per_second = p
            .int_value_or_default(ParameterKey::BatteryChargePerSecond, 50)
            .max(0);
        let battery = Rc::new(HealingBattery {
            base: ComponentBase::new(game_object),
            stored: Cell::new((i64::from(capacity) * i64::from(initial_percent) / 100) as i32),
            capacity,
            charge_per_second,
        });
        game_object.add_component_immediately(battery.clone());
        game_object.add_component_immediately(Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
            elapsed: Cell::new(0.0),
            next_charge: Cell::new(1.0),
            next_heal: Cell::new(if game_object.has_component::<Item>() {
                f64::from(attack_interval)
            } else {
                0.0
            }),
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

    fn pulse(&self, now: f64) {
        let owner = self.game_object();
        let available = self.battery.stored.get();
        if available == 0 {
            return;
        }
        let Some(mob) = self.heal_target(&owner) else {
            return;
        };
        let before = mob.get_hp();
        let amount = available
            .min(self.heal_limit)
            .min(mob.get_max_hp() - before);
        mob.apply_damage(AttackInfo::new(-amount, ElementType::Nature).with_attacker(&owner));
        let spent = (mob.get_hp() - before).clamp(0, amount);
        if spent == 0 {
            return;
        }
        self.battery.stored.set(available - spent);
        let effect = if owner.has_component::<Item>() {
            "HealingTotemHeal"
        } else {
            self.next_heal.set(now + f64::from(self.heal_cooldown));
            owner.set_status(Status::Attack);
            "LifeTreeHeal"
        };
        create_projection(
            &self.game_context(),
            &owner,
            &mob.game_object(),
            effect,
            self.heal_cooldown,
        );
    }
}

impl Component for HealingTotem {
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
        let elapsed = self.elapsed.get() + f64::from(self.game_context().get_delta_time());
        self.elapsed.set(elapsed);
        let previous = self.battery.stored.get();
        // Resolve simultaneous events in charge-first order, including on long frames.
        const EPSILON: f64 = 1e-6;
        let item = self.game_object().has_component::<Item>();
        // Only the carried totem has periodic pulses. The tree stays ready until it heals.
        let next_pulse = || {
            if item {
                self.next_heal.get()
            } else {
                f64::INFINITY
            }
        };
        while self.next_charge.get().min(next_pulse()) <= elapsed + EPSILON {
            if self.next_charge.get() <= next_pulse() + EPSILON {
                let charge_at = self.next_charge.get();
                self.next_charge.set(self.next_charge.get() + 1.0);
                if self
                    .game_object()
                    .get_component::<Item>()
                    .and_then(|item| item.get_parent())
                    .is_some_and(|carrier| carrier.in_combat())
                {
                    continue;
                }
                let charge = self
                    .battery
                    .stored
                    .get()
                    .saturating_add(self.battery.charge_per_second);
                self.battery.stored.set(charge.min(self.battery.capacity));
                // Keep intermediate charges usable when a long frame spans several seconds.
                if !item
                    && self.next_charge.get() <= elapsed + EPSILON
                    && self.next_heal.get() <= charge_at + EPSILON
                {
                    self.pulse(charge_at);
                }
            } else {
                let at = self.next_heal.get();
                self.next_heal.set(at + f64::from(self.heal_cooldown));
                self.pulse(at);
            }
        }
        if !item && self.next_heal.get() <= elapsed + EPSILON {
            self.pulse(elapsed);
        }
        if previous != self.battery.stored.get() {
            self.game_object().apply_update();
        }
    }

    component_interfaces!(
        Mob,
        Damageable,
        DamageImmunity,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        FrenzyImmune,
        MindControlImmune,
    );
}

impl DamageImmunity for HealingTotem {
    fn is_immune_to(&self, attack: &AttackInfo) -> bool {
        let owner = self.game_object();
        attack.get_damage() > 0
            && owner
                .get_component::<Item>()
                .and_then(|item| item.get_parent())
                .is_some_and(|carrier| {
                    carrier.is_active()
                        && !carrier.is_dying()
                        && carrier.get_master() == owner.get_master()
                })
    }
}

impl Mob for HealingTotem {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

impl FrenzyImmune for HealingTotem {}
impl MindControlImmune for HealingTotem {}

crate::impl_mob_damageable!(HealingTotem);
crate::impl_mob_traits!(HealingTotem);
