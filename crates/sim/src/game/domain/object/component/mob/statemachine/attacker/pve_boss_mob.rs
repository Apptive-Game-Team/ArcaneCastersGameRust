//! Port of `J/game/domain/object/component/mob/statemachine/attacker/PVEBossMob.java`.
//!
//! # Subclassing
//!
//! A subclass embeds [`PVEBossMob`] as `parent`, implements [`AsPveBossMob`] and may override
//! `castMagic` by overriding [`AsPveBossMob::cast_magic_virtual`] (the behavior closure built in
//! [`PVEBossMob::build`] calls that method, as Java's `this::castMagic` is virtual). `super.castMagic`
//! is the inherent [`PVEBossMob::cast_magic`].
//!
//! # Missing dependency
//!
//! Java's `Magic`, `AbstractSpawnMagic` and `MagicInputHandler.handleBotMagicInput` belong to the
//! magic track, so the boss casts through the narrow trait [`BossMagic`] instead.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::FrenzyImmune;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_objective_target::PveObjectiveTarget;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Absorbs the rounding of summing deltaTime in float, so a 2 s cooldown counted down in 1/60 s
/// steps is ready on the 120th frame rather than the 121st.
const COOLDOWN_EPSILON_SECONDS: f32 = 1e-4;

/// The slice of Java's `Magic` that `PVEBossMob` uses. The magic track's `Magic` implements it:
///
/// - `get_id` is the public field `Magic.id`;
/// - `is_spawn` is `magic instanceof AbstractSpawnMagic`;
/// - `cast` is `gameContext.getMagicInputHandler().handleBotMagicInput(gameContext, master, this,
///   target, origin).valid()`.
pub trait BossMagic {
    fn get_id(&self) -> i64;
    fn is_spawn(&self) -> bool;
    fn cast(&self, context: &GameContext, master: Master, target: Vector3, origin: Vector3)
    -> bool;
}

/// Java's `getComponent(PVEBossMob.class)`: implemented by `PVEBossMob` and its subclasses, and
/// listed in their `component_interfaces!`.
pub trait AsPveBossMob: AsBehaviorMob {
    fn as_pve_boss_mob(&self) -> &PVEBossMob;

    /// The virtual `castMagic(target)`. Defaults to `PVEBossMob.castMagic`.
    fn cast_magic_virtual(&self, target: &GameObjectRef) -> bool {
        self.as_pve_boss_mob().cast_magic(target)
    }
}

pub struct PVEBossMob {
    parent: BehaviorMob,
    magics: Vec<Rc<dyn BossMagic>>,
    /// Seconds of game time before each magic may be cast again, counted down every frame.
    cooldown_remaining: RefCell<HashMap<i64, f32>>,
}

impl PVEBossMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        magics: Vec<Rc<dyn BossMagic>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                magics,
            )
        })
    }

    /// The constructor body, for a subclass's own constructor. `this` is the outermost component
    /// from `Rc::new_cyclic`.
    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsPveBossMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        magics: Vec<Rc<dyn BossMagic>>,
    ) -> Self {
        let weak = this.clone();
        // setBehavior(this::castMagic)
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            weak.upgrade()
                .is_some_and(|boss| boss.cast_magic_virtual(target))
        });
        Self {
            parent: BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                Some(behavior),
                false,
            ),
            magics,
            cooldown_remaining: RefCell::new(HashMap::new()),
        }
    }

    pub fn behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }

    /// `protected final List<Magic> magics`.
    pub fn magics(&self) -> &[Rc<dyn BossMagic>] {
        &self.magics
    }

    /// `update()`.
    pub fn update(&self) {
        let delta_time = self
            .parent
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time();
        for remaining in self.cooldown_remaining.borrow_mut().values_mut() {
            *remaining = (*remaining - delta_time).max(0.0);
        }
        self.parent.update();
    }

    /// `castMagic(target)`.
    pub fn cast_magic(&self, target: &GameObjectRef) -> bool {
        self.cast_magics_in_order(Some(target), &self.magics)
    }

    pub fn cast_magics_in_order(
        &self,
        target: Option<&GameObjectRef>,
        magic_order: &[Rc<dyn BossMagic>],
    ) -> bool {
        if magic_order.is_empty() {
            return false;
        }
        for magic in magic_order {
            if self.try_cast_magic(Some(magic), target) {
                return true;
            }
        }
        false
    }

    pub fn try_cast_magic(
        &self,
        magic: Option<&Rc<dyn BossMagic>>,
        target: Option<&GameObjectRef>,
    ) -> bool {
        let Some(magic) = magic else {
            return false;
        };
        if !self.is_cooldown_ready(magic.as_ref()) {
            return false;
        }

        // A spawn puts its bodies down where the caster stands; everything else lands on the target.
        let game_object = self.parent.game_object();
        let cast_target = if magic.is_spawn() {
            Some(&game_object)
        } else {
            target
        };
        let Some(cast_target) = cast_target else {
            return false;
        };

        let context = self.parent.mob_base().component_base().game_context();
        let valid = magic.cast(
            &context,
            game_object.get_master(),
            cast_target.get_position(),
            game_object.get_position(),
        );
        if !valid {
            return false;
        }

        self.set_cooldown(magic.as_ref());
        true
    }

    fn is_cooldown_ready(&self, magic: &dyn BossMagic) -> bool {
        self.cooldown_remaining
            .borrow()
            .get(&magic.get_id())
            .copied()
            .unwrap_or(0.0)
            <= COOLDOWN_EPSILON_SECONDS
    }

    fn set_cooldown(&self, magic: &dyn BossMagic) {
        self.cooldown_remaining
            .borrow_mut()
            .insert(magic.get_id(), Self::resolve_cooldown_sec(magic));
    }

    fn resolve_cooldown_sec(_magic: &dyn BossMagic) -> f32 {
        2.0
    }
}

impl AsBehaviorMob for PVEBossMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

impl AsPveBossMob for PVEBossMob {
    fn as_pve_boss_mob(&self) -> &PVEBossMob {
        self
    }
}

impl PveObjectiveTarget for PVEBossMob {
    fn is_terminal(&self) -> bool {
        self.parent.game_object().is_destroyed() || Mob::get_hp(self) <= 0
    }
}

impl FrenzyImmune for PVEBossMob {}

impl Component for PVEBossMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        self.parent.start();
    }

    fn update(&self) {
        PVEBossMob::update(self);
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!(AsPveBossMob, PveObjectiveTarget, FrenzyImmune);
}

impl Mob for PVEBossMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(PVEBossMob);
crate::impl_mob_traits!(PVEBossMob, objective_target);
crate::impl_behavior_mob_traits!(PVEBossMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    struct AlwaysValidMagic;

    impl BossMagic for AlwaysValidMagic {
        fn get_id(&self) -> i64 {
            1
        }

        fn is_spawn(&self) -> bool {
            false
        }

        fn cast(&self, _: &GameContext, _: Master, _: Vector3, _: Vector3) -> bool {
            true
        }
    }

    fn a_cast_magic_is_ready_again_after_two_seconds_at(tick_rate: i32) {
        let context = GameContext::for_test();
        context.set_delta_time(1.0 / tick_rate as f32);
        let boss = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::ZapMouse,
            Vector3::ZERO,
            &context,
        );
        let target = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::ZapMouse,
            Vector3::new(3.0, 0.0, 0.0),
            &context,
        );
        let magic: Rc<dyn BossMagic> = Rc::new(AlwaysValidMagic);
        let mob = PVEBossMob::new(&boss, 100, 1.0, 0, 1.0, 5.0, vec![magic.clone()]);

        assert!(mob.try_cast_magic(Some(&magic), Some(&target)));
        let mut frames = 0;
        let mut cast;
        loop {
            Component::update(mob.as_ref());
            frames += 1;
            cast = mob.try_cast_magic(Some(&magic), Some(&target));
            if cast || frames >= 10 * tick_rate {
                break;
            }
        }

        assert_eq!(frames as f64 / tick_rate as f64, 2.0);
    }

    #[test]
    fn a_cast_magic_is_ready_again_after_two_seconds_at_20_ticks_per_second() {
        a_cast_magic_is_ready_again_after_two_seconds_at(20);
    }

    #[test]
    fn a_cast_magic_is_ready_again_after_two_seconds_at_60_ticks_per_second() {
        a_cast_magic_is_ready_again_after_two_seconds_at(60);
    }
}
