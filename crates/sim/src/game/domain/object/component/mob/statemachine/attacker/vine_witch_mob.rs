//! Port of `J/game/domain/object/component/mob/statemachine/attacker/VineWitchMob.java`.
//!
//! # Missing dependency
//!
//! Java's `VineFanMagic` belongs to the magic track, so the rage pattern casts through the narrow
//! trait [`VineFan`].

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::pve_boss_mob::{AsPveBossMob, BossMagic, PVEBossMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::{self, Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob_status_hooks::FrenzyImmune;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_objective_target::PveObjectiveTarget;
use crate::game::dto::{Master, Status};
use crate::game::service::game_context::GameContext;
use crate::game::util::combat_range;

const RAGE_WAVE_COUNT: i32 = 4;
const RAGE_CAST_INTERVAL_SEC: f32 = 0.45;

/// The slice of Java's `VineFanMagic` that `VineWitchMob` uses. The magic track's `VineFanMagic`
/// implements it with `run(gameContext, master, castOrigin, targetPosition)`.
pub trait VineFan {
    fn run(
        &self,
        context: &GameContext,
        master: Master,
        cast_origin: Vector3,
        target_position: Vector3,
    );
}

pub struct VineWitchMob {
    parent: PVEBossMob,
    vine_fan_magic: Option<Rc<dyn VineFan>>,
    rage_pattern_activated: Cell<bool>,
    remaining_rage_cast_count: Cell<i32>,
    rage_cast_timer: Cell<f32>,
}

impl VineWitchMob {
    /// Whether the rage fan resolved; without it the witch never casts the fan.
    pub fn has_vine_fan(&self) -> bool {
        self.vine_fan_magic.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        magics: Vec<Rc<dyn BossMagic>>,
        vine_fan_magic: Option<Rc<dyn VineFan>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            parent: PVEBossMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                magics,
            ),
            vine_fan_magic,
            rage_pattern_activated: Cell::new(false),
            remaining_rage_cast_count: Cell::new(0),
            rage_cast_timer: Cell::new(0.0),
        })
    }

    fn behavior_mob(&self) -> &BehaviorMob {
        self.parent.behavior_mob()
    }

    fn handle_rage_pattern_casts(&self) {
        if self.remaining_rage_cast_count.get() <= 0 {
            return;
        }
        let Some(vine_fan_magic) = &self.vine_fan_magic else {
            return;
        };

        let rage_target = self.resolve_rage_target();
        let Some(rage_target) = rage_target.filter(|target| self.is_rage_target_in_range(target))
        else {
            return;
        };

        let delta_time = self.game_context().get_delta_time();
        self.rage_cast_timer
            .set(self.rage_cast_timer.get() + delta_time);
        while self.rage_cast_timer.get() >= RAGE_CAST_INTERVAL_SEC
            && self.remaining_rage_cast_count.get() > 0
        {
            self.rage_cast_timer
                .set(self.rage_cast_timer.get() - RAGE_CAST_INTERVAL_SEC);
            self.cast_rage_fan(vine_fan_magic.as_ref(), &rage_target);
            self.remaining_rage_cast_count
                .set(self.remaining_rage_cast_count.get() - 1);
        }
    }

    fn cast_rage_fan(&self, vine_fan_magic: &dyn VineFan, rage_target: &GameObjectRef) {
        let cast_origin = self.game_object().get_position();
        vine_fan_magic.run(
            &self.game_context(),
            self.game_object().get_master(),
            cast_origin,
            rage_target.get_position(),
        );
        self.announce_pose("VineWitchFan", rage_target.get_position(), 5.0 / 12.0);
    }

    fn cast_regular_magic(&self, target: &GameObjectRef) -> bool {
        if !self.parent.cast_magic(target) {
            return false;
        }
        self.announce_pose("VineWitchCast", target.get_position(), 0.5);
        true
    }

    fn announce_pose(&self, projection_type: &str, target: Vector3, duration: f32) {
        projection::create_projection_from_object(
            &self.game_context(),
            &self.game_object(),
            target,
            projection_type,
            duration,
        );
    }

    fn resolve_rage_target(&self) -> Option<GameObjectRef> {
        let behavior = self.behavior_mob();
        if let Some(target) = behavior.get_target() {
            if target.get_status() != Status::Destroyed {
                return Some(target);
            }
        }

        let detected = behavior.get_detector().detect(&self.game_object());
        let detected = detected.filter(|detected| detected.get_status() != Status::Destroyed)?;

        behavior.set_target(Some(detected.clone()));
        behavior.set_target_radius(
            detected
                .get_first_circle_collider()
                .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
                .unwrap_or(0.0),
        );
        Some(detected)
    }

    fn is_rage_target_in_range(&self, rage_target: &GameObject) -> bool {
        if rage_target.get_status() == Status::Destroyed {
            return false;
        }

        combat_range::contains(
            &self.game_object(),
            rage_target,
            self.behavior_mob().get_attack_range() as f64,
        )
    }
}

impl AsBehaviorMob for VineWitchMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.behavior_mob()
    }
}

impl AsPveBossMob for VineWitchMob {
    fn as_pve_boss_mob(&self) -> &PVEBossMob {
        &self.parent
    }

    fn cast_magic_virtual(&self, target: &GameObjectRef) -> bool {
        if self.remaining_rage_cast_count.get() > 0 {
            if self.vine_fan_magic.is_none() {
                self.remaining_rage_cast_count.set(0);
                return self.cast_regular_magic(target);
            }
            return true;
        }
        self.cast_regular_magic(target)
    }
}

impl PveObjectiveTarget for VineWitchMob {
    fn is_terminal(&self) -> bool {
        self.parent.is_terminal()
    }
}

impl FrenzyImmune for VineWitchMob {}

impl Component for VineWitchMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        self.behavior_mob().start();
    }

    fn update(&self) {
        self.parent.update();
        self.handle_rage_pattern_casts();
    }

    fn on_destroy(&self) {
        self.behavior_mob().on_destroy();
    }

    crate::behavior_mob_interfaces!(AsPveBossMob, PveObjectiveTarget, FrenzyImmune);
}

impl Mob for VineWitchMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.behavior_mob().on_death();
    }
}

impl Damageable for VineWitchMob {
    fn on_damaged(&self, attack_info: AttackInfo) {
        mob::on_damaged(self.mob_base(), attack_info);

        let hp = self.mob_base().hp();
        if !self.rage_pattern_activated.get() && hp > 0 && hp <= self.mob_base().max_hp() / 2 {
            self.rage_pattern_activated.set(true);
            self.remaining_rage_cast_count.set(RAGE_WAVE_COUNT);
            // Trigger first cast immediately on next update tick.
            self.rage_cast_timer.set(RAGE_CAST_INTERVAL_SEC);
            if self.vine_fan_magic.is_some() {
                self.announce_pose(
                    "VineWitchRage",
                    self.game_object().get_position(),
                    8.0 / 12.0,
                );
            }
        }
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.mob_base().on_damaged_with_delay(attack_info, delay);
    }
}

crate::impl_mob_traits!(VineWitchMob, objective_target);
crate::impl_behavior_mob_traits!(VineWitchMob);
