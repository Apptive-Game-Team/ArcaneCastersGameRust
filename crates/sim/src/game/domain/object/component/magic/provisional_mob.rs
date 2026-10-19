//! A stand-in for the part of `J/.../component/mob/Mob.java` that `Drop`, `Leafair` and `Spawner`
//! (all `extends Mob` in Java) use.
//!
//! The mob track ports the whole `Mob` class into `component/mob/mob.rs`. Until that lands, the
//! three magic components keep their hit points, delayed hits and damage rules here, written from
//! `Mob.java` line for line. Left out because no magic component can reach it: `AerialDeathFall`
//! (a `Drop` has no `ZPhysics`) and `DeathField.spawn` (it skips every `Drop`, and `Spawner`
//! never calls `applyDamage`). When `Mob` is ported, replace this file with its embedded state.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::elemental_chart;
use crate::game::domain::object::component::combat_death_listener::CombatDeathListener;
use crate::game::domain::object::component::component::{downcast_component, is_instance};
use crate::game::domain::object::component::damage_immunity::DamageImmunity;
use crate::game::domain::object::component::damage_interceptor::DamageInterceptor;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::stat::Stat;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;

/// Marker for the falling magics (`Drop` and its subclass `Leafair`). Java's `DeathField` asks
/// `getComponent(Drop.class)`; the mob track asks `has_component::<dyn FallingMagic>()` instead.
pub trait FallingMagic {}

/// `Mob`'s fields and rules.
pub struct ProvisionalMob {
    hp: Cell<i32>,
    max_hp: Cell<i32>,
    speed: RefCell<Stat>,
    delayed_attack_info_list: RefCell<Vec<(AttackInfo, f32)>>,
}

impl ProvisionalMob {
    pub fn new(max_hp: i32, speed: f32) -> Self {
        Self {
            hp: Cell::new(max_hp),
            max_hp: Cell::new(max_hp),
            speed: RefCell::new(Stat::new(speed)),
            delayed_attack_info_list: RefCell::new(Vec::new()),
        }
    }

    pub fn get_hp(&self) -> i32 {
        self.hp.get()
    }

    pub fn set_hp(&self, hp: i32) {
        self.hp.set(hp);
    }

    pub fn get_max_hp(&self) -> i32 {
        self.max_hp.get()
    }

    pub fn set_max_hp(&self, max_hp: i32) {
        self.max_hp.set(max_hp);
    }

    pub fn get_speed(&self) -> &RefCell<Stat> {
        &self.speed
    }

    pub fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: self.hp.get() as f32,
            max_value: self.max_hp.get() as f32,
            category: GaugeCategory::Hp,
        }
    }

    /// `Mob.onDamaged(AttackInfo, float)`.
    pub fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.delayed_attack_info_list
            .borrow_mut()
            .push((attack_info, delay));
    }

    /// `Mob.update()`: `on_damaged` is the owner's (possibly overridden) `onDamaged`.
    pub fn handle_delayed_attack_info(&self, delta_time: f32, on_damaged: impl Fn(AttackInfo)) {
        // the owner's onDamaged may queue another delayed hit, so no borrow is held across it
        let mut pending = std::mem::take(&mut *self.delayed_attack_info_list.borrow_mut());
        let mut remaining = Vec::new();
        for (attack_info, delay) in pending.drain(..) {
            let delay = delay - delta_time;
            if delay <= 0.0 {
                on_damaged(attack_info);
            } else {
                remaining.push((attack_info, delay));
            }
        }
        let mut list = self.delayed_attack_info_list.borrow_mut();
        remaining.append(&mut list);
        *list = remaining;
    }

    /// `Mob.onDamaged(AttackInfo)`.
    pub fn on_damaged(
        &self,
        game_object: &GameObject,
        attack_info: AttackInfo,
        on_death: impl Fn(),
    ) {
        if game_object.is_dying() {
            return;
        }
        // Checked before the interceptors so an immune hit does not spend a Bubble or apply
        // element reactions.
        if Self::is_immune(game_object, &attack_info) {
            return;
        }
        for interceptor in game_object.get_components::<dyn DamageInterceptor>() {
            if interceptor.before_damage(&attack_info) {
                return;
            }
        }
        for effect in game_object.get_components::<dyn BaseStatusEffect>() {
            for element in attack_info.get_element() {
                effect.on_attacked(*element);
            }
        }
        self.apply_damage(game_object, attack_info, on_death);
    }

    fn is_immune(game_object: &GameObject, attack_info: &AttackInfo) -> bool {
        game_object
            .get_components::<dyn DamageImmunity>()
            .iter()
            .any(|immunity| immunity.is_immune_to(attack_info))
    }

    /// `Mob.applyDamage(AttackInfo)`; `on_death` is the concrete `onDeath()`.
    pub fn apply_damage(
        &self,
        game_object: &GameObject,
        attack_info: AttackInfo,
        on_death: impl Fn(),
    ) {
        if game_object.is_dying() || Self::is_immune(game_object, &attack_info) {
            return;
        }
        let context = game_object.get_game_context();
        if attack_info.get_attacker_id() != 0 && attack_info.get_damage() > 0 {
            context.add_event(GameEventDto::hit(
                attack_info.get_attacker_id(),
                game_object.get_id(),
            ));
        }
        let defender_elements: Vec<_> = game_object.element_total().into_iter().collect();
        let attacker_elements: Vec<_> = attack_info.get_element().iter().copied().collect();
        // `hp -= int * float` narrows the float result back to int
        let multiplier = elemental_chart::compute_pairwise_product_multiplier(
            &attacker_elements,
            &defender_elements,
        );
        self.hp
            .set((self.hp.get() as f32 - attack_info.get_damage() as f32 * multiplier) as i32);
        game_object.apply_update();
        if self.hp.get() <= 0 && !game_object.is_destroyed() {
            for listener in game_object.get_components::<dyn CombatDeathListener>() {
                listener.on_combat_death();
            }
            on_death();
        } else if self.hp.get() > self.max_hp.get() {
            self.hp.set(self.max_hp.get());
        }
    }
}

/// `target.getComponents(Mob.class)` cast to `Damageable`, which `Mob` implements in Java.
pub(crate) fn mob_damageables(target: &GameObject) -> Vec<Rc<dyn Damageable>> {
    target
        .get_all_components()
        .iter()
        .filter(|component| is_instance::<dyn Mob>(component.as_ref()))
        .filter_map(downcast_component::<dyn Damageable>)
        .collect()
}
