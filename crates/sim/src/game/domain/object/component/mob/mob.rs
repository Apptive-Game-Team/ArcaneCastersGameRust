//! Port of `J/game/domain/object/component/mob/Mob.java`.
//!
//! Java's abstract `Mob` class becomes two pieces:
//!
//! - [`MobBase`], the shared fields (`hp`, `maxHp`, `speed`, the delayed hits) that every concrete
//!   mob embeds, directly or through its parent class's struct;
//! - the [`Mob`] trait, the methods. Every concrete mob implements it and lists it in
//!   `component_interfaces!`, so `get_component::<dyn Mob>()` finds any subclass the way
//!   `getComponent(Mob.class)` does.
//!
//! # Virtual calls from a parent class
//!
//! Java subclasses override `onDeath`, `onDamaged`, `applyDamage`, `fallsOnDeath` and
//! `leavesDeathField`, and the parent class calls them virtually. A Rust parent struct cannot see
//! the struct that embeds it, so [`MobBase`] keeps a weak pointer to the outermost component
//! (`this`), set at construction with `Rc::new_cyclic`. Every virtual call from parent code goes
//! through [`MobBase::this`], which reaches the overriding implementation.
//!
//! # The interfaces every mob lists
//!
//! Each concrete mob writes `impl Damageable` (usually through [`impl_mob_damageable!`]) and
//! [`impl_mob_traits!`], which implements `SpeedHolder`, `GaugeComponent` and `PveHealthMob`, and
//! lists at least `Mob, Damageable, SpeedHolder, GaugeComponent, PveHealthMob` in
//! `component_interfaces!`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use tracing::trace;

use super::aerial_death_fall::AerialDeathFall;
use super::death_field::DeathField;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::combat_death_listener::CombatDeathListener;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damage_immunity::DamageImmunity;
use crate::game::domain::object::component::damage_interceptor::DamageInterceptor;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::stat::Stat;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;

/// The fields of Java's `Mob`.
pub struct MobBase {
    component: ComponentBase,
    this: Weak<dyn Mob>,
    hp: Cell<i32>,
    max_hp: Cell<i32>,
    speed: RefCell<Stat>,
    delayed_attack_info_list: RefCell<Vec<(AttackInfo, f32)>>,
}

impl MobBase {
    /// `Mob(gameObject, maxHp, speed)`. `this` is the outermost component, from
    /// `Rc::new_cyclic`; it cannot be upgraded until the constructor returns.
    pub fn new(game_object: &GameObject, this: Weak<dyn Mob>, max_hp: i32, speed: f32) -> Self {
        Self {
            component: ComponentBase::new(game_object),
            this,
            hp: Cell::new(max_hp),
            max_hp: Cell::new(max_hp),
            speed: RefCell::new(Stat::new(speed)),
            delayed_attack_info_list: RefCell::new(Vec::new()),
        }
    }

    pub fn component_base(&self) -> &ComponentBase {
        &self.component
    }

    /// The outermost component, for the virtual calls Java makes on `this`.
    pub fn this(&self) -> Rc<dyn Mob> {
        self.this
            .upgrade()
            .expect("mob called after its component was dropped")
    }

    pub fn this_weak(&self) -> &Weak<dyn Mob> {
        &self.this
    }

    pub fn game_object(&self) -> crate::game::domain::object::game_object::GameObjectRef {
        self.component.game_object()
    }

    pub fn hp(&self) -> i32 {
        self.hp.get()
    }

    /// Java subclasses write the protected `hp` field directly.
    pub fn set_hp(&self, hp: i32) {
        self.hp.set(hp);
    }

    pub fn max_hp(&self) -> i32 {
        self.max_hp.get()
    }

    /// Java subclasses write the protected `maxHp` field directly.
    pub fn set_max_hp(&self, max_hp: i32) {
        self.max_hp.set(max_hp);
    }

    pub fn speed(&self) -> &RefCell<Stat> {
        &self.speed
    }

    /// `getGauge()`.
    pub fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: self.hp.get() as f32,
            max_value: self.max_hp.get() as f32,
            category: GaugeCategory::Hp,
        }
    }

    /// `onDamaged(attackInfo, delay)`.
    pub fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.delayed_attack_info_list
            .borrow_mut()
            .push((attack_info, delay));
    }

    /// `Mob.update()`: `handleDelayedAttackInfo`. A hit that comes due goes through the outermost
    /// component's `onDamaged`, which a subclass may override.
    pub fn update(&self) {
        let delta_time = self.component.game_context().get_delta_time();
        // Count the timers down and take the due hits out before calling onDamaged, so a hit
        // that queues another delayed hit does not run into the borrow.
        let due: Vec<AttackInfo> = {
            let mut list = self.delayed_attack_info_list.borrow_mut();
            let mut due = Vec::new();
            list.retain_mut(|(attack_info, remaining)| {
                *remaining -= delta_time;
                if *remaining <= 0.0 {
                    due.push(attack_info.clone());
                    false
                } else {
                    true
                }
            });
            due
        };
        if due.is_empty() {
            return;
        }
        let this = self.this();
        for attack_info in due {
            this.on_damaged(attack_info);
        }
    }
}

/// Java's abstract `Mob`. `on_death` is abstract; the rest have Java's bodies.
pub trait Mob: Component + Damageable {
    fn mob_base(&self) -> &MobBase;

    /// `onDeath()`.
    fn on_death(&self);

    /// Whether an aerial mob should fall before it dies. Mobs whose death happens at a point --
    /// an explosion, say -- override this so the effect lands where they died instead of where
    /// the corpse would have come down.
    fn falls_on_death(&self) -> bool {
        true
    }

    /// A mob that must not leave an element field where it dies (a PVE gate keeper) overrides
    /// this.
    fn leaves_death_field(&self) -> bool {
        true
    }

    /// `applyDamage`. `PlayerHealthComponent` overrides it and calls [`apply_damage`] as `super`.
    fn apply_damage(&self, attack_info: AttackInfo) {
        apply_damage(self.mob_base(), attack_info);
    }

    fn get_hp(&self) -> i32 {
        self.mob_base().hp()
    }

    fn get_max_hp(&self) -> i32 {
        self.mob_base().max_hp()
    }

    fn get_speed(&self) -> &RefCell<Stat> {
        self.mob_base().speed()
    }

    /// Overrides both max hp and current hp after the mob is already constructed, and tells the
    /// client the new gauge right away. A PVE scenario installer uses this to give the same boss
    /// prefab a different hp per stage without touching the prefab's own parameter hp.
    fn override_max_hp(&self, new_max_hp: i32) {
        if new_max_hp <= 0 {
            return;
        }
        let base = self.mob_base();
        base.max_hp.set(new_max_hp);
        base.hp.set(new_max_hp);
        base.game_object().apply_update();
    }

    fn drain_hp_above_fraction(&self, floor_fraction: f32) -> i32 {
        let base = self.mob_base();
        let floor_hp = (base.max_hp() as f32 * floor_fraction.clamp(0.0, 1.0)).ceil() as i32;
        let drained_hp = (base.hp() - floor_hp).max(0);
        if drained_hp == 0 {
            return 0;
        }
        base.hp.set(base.hp() - drained_hp);
        base.game_object().apply_update();
        drained_hp
    }
}

/// Java's `Mob.onDamaged(AttackInfo)`, for the `Damageable` impl of every mob (and as `super` for
/// an override).
pub fn on_damaged(base: &MobBase, attack_info: AttackInfo) {
    let game_object = base.game_object();
    if game_object.is_dying() {
        return;
    }
    // Checked before the interceptors so an immune hit does not spend a Bubble or apply
    // element reactions.
    if is_immune(&game_object, &attack_info) {
        return;
    }

    for interceptor in game_object.get_components::<dyn DamageInterceptor>() {
        if interceptor.before_damage(&attack_info) {
            return;
        }
    }

    for effect in game_object.get_components::<dyn BaseStatusEffect>() {
        for element in attack_info.get_element().iter().copied() {
            effect.on_attacked(element);
        }
    }
    base.this().apply_damage(attack_info);
}

/// applyDamage is also called directly (DOT and Snared ticks, falls, totems), so immunity is
/// checked here as well as in onDamaged.
fn is_immune(game_object: &GameObject, attack_info: &AttackInfo) -> bool {
    game_object
        .get_components::<dyn DamageImmunity>()
        .iter()
        .any(|immunity| immunity.is_immune_to(attack_info))
}

/// Java's `Mob.applyDamage`, the body behind [`Mob::apply_damage`].
pub fn apply_damage(base: &MobBase, attack_info: AttackInfo) {
    let game_object = base.game_object();
    if game_object.is_dying() || is_immune(&game_object, &attack_info) {
        return;
    }

    trace!(
        "Mob : onDamaged hp: {} damage: {} element: {:?} ",
        base.hp(),
        attack_info.get_damage(),
        attack_info.get_element()
    );
    if attack_info.get_attacker_id() != 0 && attack_info.get_damage() > 0 {
        base.component.game_context().add_event(GameEventDto::hit(
            attack_info.get_attacker_id(),
            game_object.get_id(),
        ));
    }
    let defender_elements = game_object.element_total();
    let multiplier =
        compute_pairwise_product_multiplier(attack_info.get_element(), &defender_elements);
    // Java: `this.hp -= damage * multiplier`, an int compound assignment over a float: the
    // subtraction runs in float and the result is truncated back to int.
    let hp = (base.hp() as f32 - attack_info.get_damage() as f32 * multiplier) as i32;
    base.hp.set(hp);
    game_object.apply_update();
    if hp <= 0 && !game_object.is_destroyed() {
        let this = base.this();
        if AerialDeathFall::try_start(&this) {
            return;
        }
        complete_death(this.as_ref());
    } else if hp > base.max_hp() {
        base.hp.set(base.max_hp());
    }
}

/// notifies the combat death listeners and runs the concrete death behavior
pub fn complete_death(mob: &dyn Mob) {
    let game_object = mob.mob_base().game_object();
    for listener in game_object.get_components::<dyn CombatDeathListener>() {
        listener.on_combat_death();
    }
    if mob.leaves_death_field() {
        DeathField::spawn(&game_object);
    }
    mob.on_death();
}

// `ElementalChart` (J/game/domain/magic/ElementalChart.java) belongs to the magic package, which
// another track ports. This is a private copy of the one method `Mob` uses; replace it with
// `domain::magic::elemental_chart::compute_pairwise_product_multiplier` once that file lands.
// row: ATK, col: DEF, indexed in ElementType declaration order.
const ELEMENTAL_CHART: [[f32; 7]; 7] = [
    [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    [1.0, 1.0, 0.5, 2.0, 1.0, 1.0, 1.0],
    [1.0, 2.0, 1.0, 0.5, 1.0, 1.0, 1.0],
    [1.0, 0.5, 2.0, 1.0, 2.0, 0.5, 1.0],
    [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    [1.0, 0.5, 1.5, 1.5, 0.5, 1.5, 0.5],
    [1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 1.0],
];

fn element_index(element: ElementType) -> usize {
    match element {
        ElementType::None => 0,
        ElementType::Fire => 1,
        ElementType::Water => 2,
        ElementType::Nature => 3,
        ElementType::Lightning => 4,
        ElementType::Rock => 5,
        ElementType::Wind => 6,
    }
}

fn compute_pairwise_product_multiplier(
    atk_elements: &BTreeSet<ElementType>,
    def_elements: &BTreeSet<ElementType>,
) -> f32 {
    let none = [ElementType::None];
    let atk: Vec<ElementType> = if atk_elements.is_empty() {
        none.to_vec()
    } else {
        atk_elements.iter().copied().collect()
    };
    let def: Vec<ElementType> = if def_elements.is_empty() {
        none.to_vec()
    } else {
        def_elements.iter().copied().collect()
    };
    let mut sum = 0.0f32;
    let mut count = 0;
    for a in &atk {
        for d in &def {
            sum += ELEMENTAL_CHART[element_index(*a)][element_index(*d)];
            count += 1;
        }
    }
    if count == 0 {
        return 1.0;
    }
    sum / count as f32
}

/// Implements `Damageable` for a mob with Java's `Mob.onDamaged` bodies. A mob that overrides
/// `onDamaged` writes the impl by hand and calls [`on_damaged`] as `super`.
#[macro_export]
macro_rules! impl_mob_damageable {
    ($ty:ty) => {
        impl $crate::game::domain::object::component::damageable::Damageable for $ty {
            fn on_damaged(&self, attack_info: $crate::game::domain::attack_info::AttackInfo) {
                $crate::game::domain::object::component::mob::mob::on_damaged(
                    $crate::game::domain::object::component::mob::mob::Mob::mob_base(self),
                    attack_info,
                );
            }

            fn on_damaged_with_delay(
                &self,
                attack_info: $crate::game::domain::attack_info::AttackInfo,
                delay: f32,
            ) {
                $crate::game::domain::object::component::mob::mob::Mob::mob_base(self)
                    .on_damaged_with_delay(attack_info, delay);
            }
        }
    };
}

/// Implements the interfaces every mob carries besides `Mob` and `Damageable`: `SpeedHolder`
/// (`Mob.getSpeed`), `GaugeComponent` (`Mob.getGauge`) and `PveHealthMob` (the PVE engine's view
/// of `Mob`). Pass `objective_target` for a class that implements `PveObjectiveTarget` and
/// `spawner` for `Spawner`, so `PveHealthMob` answers Java's `instanceof` checks.
#[macro_export]
macro_rules! impl_mob_traits {
    ($ty:ty) => {
        $crate::impl_mob_traits!($ty, objective_target = false, spawner = false);
    };
    ($ty:ty, objective_target) => {
        $crate::impl_mob_traits!($ty, objective_target = true, spawner = false);
    };
    ($ty:ty, spawner) => {
        $crate::impl_mob_traits!($ty, objective_target = false, spawner = true);
    };
    ($ty:ty, objective_target = $objective:expr, spawner = $spawner:expr) => {
        impl $crate::game::domain::object::component::mob_status_hooks::SpeedHolder for $ty {
            fn get_speed(&self) -> &::std::cell::RefCell<$crate::game::domain::stat::Stat> {
                $crate::game::domain::object::component::mob::mob::Mob::mob_base(self).speed()
            }
        }

        impl $crate::game::domain::object::component::gauge_component::GaugeComponent for $ty {
            fn get_gauge(&self) -> $crate::game::dto::frame::gauge_dto::GaugeDto {
                $crate::game::domain::object::component::mob::mob::Mob::mob_base(self).get_gauge()
            }
        }

        impl $crate::game::domain::pve::pve_health_mob::PveHealthMob for $ty {
            fn get_hp(&self) -> i32 {
                $crate::game::domain::object::component::mob::mob::Mob::get_hp(self)
            }

            fn get_max_hp(&self) -> i32 {
                $crate::game::domain::object::component::mob::mob::Mob::get_max_hp(self)
            }

            fn override_max_hp(&self, new_max_hp: i32) {
                $crate::game::domain::object::component::mob::mob::Mob::override_max_hp(
                    self, new_max_hp,
                );
            }

            fn is_objective_target(&self) -> bool {
                $objective
            }

            fn is_spawner(&self) -> bool {
                $spawner
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairwise_multiplier_averages_every_pair() {
        let fire: BTreeSet<_> = [ElementType::Fire].into();
        let nature: BTreeSet<_> = [ElementType::Nature].into();
        let both: BTreeSet<_> = [ElementType::Water, ElementType::Nature].into();
        assert_eq!(compute_pairwise_product_multiplier(&fire, &nature), 2.0);
        assert_eq!(
            compute_pairwise_product_multiplier(&BTreeSet::new(), &nature),
            1.0
        );
        // fire vs water 0.5, fire vs nature 2.0
        assert_eq!(compute_pairwise_product_multiplier(&fire, &both), 1.25);
    }
}
