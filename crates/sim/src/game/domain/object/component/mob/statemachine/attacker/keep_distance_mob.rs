//! Port of `J/game/domain/object/component/mob/statemachine/attacker/KeepDistanceMob.java`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use tracing::warn;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::statuseffect::stun_status_effect::StunStatusEffect;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::{
    DETECTING_INTERVAL, Detector,
};
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::util::combat_range;

const RANGE_TOLERANCE: f32 = 0.25;

pub struct KeepDistanceMob {
    mob: MobBase,
    detector: ClosestEnemyDetector,
    preferred_range: f32,
    rigid_body: RefCell<Option<Rc<RigidBody>>>,
    target: RefCell<Option<GameObjectRef>>,
    detect_timer: Cell<f32>,
}

impl KeepDistanceMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        preferred_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, speed),
            detector: ClosestEnemyDetector::new(&game_object.get_game_context(), target_mask),
            preferred_range,
            rigid_body: RefCell::new(None),
            target: RefCell::new(None),
            detect_timer: Cell::new(0.0),
        })
    }

    fn detect_target(&self) {
        let target = self.detector.detect(&self.game_object());
        *self.target.borrow_mut() = target;
    }

    fn is_valid_target(&self, target: Option<&GameObject>) -> bool {
        let Some(target) = target else {
            return false;
        };
        target.get_status() != Status::Destroyed
            && target_relation::can_attack(&self.game_object(), target)
    }

    fn move_toward_target(&self, target: &GameObject) {
        self.move_in_direction(
            target
                .get_position()
                .subtract(self.game_object().get_position())
                .grounded(),
        );
    }

    fn move_in_direction(&self, direction: Vector3) {
        let Some(rigid_body) = self.rigid_body.borrow().clone() else {
            warn!(
                "[KeepDistanceMoveSkipped] {:?} has no RigidBody; skipping move update",
                self.game_object().get_type()
            );
            return;
        };
        let normalized = direction.normalize();
        if normalized.distance(Vector3::ZERO) == 0.0 {
            return;
        }
        self.game_object().face_x(normalized.x);
        rigid_body.add_velocity(normalized.multiply(self.mob.speed().borrow().total()));
    }
}

impl Component for KeepDistanceMob {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn start(&self) {
        *self.rigid_body.borrow_mut() = self.game_object().get_component::<RigidBody>();
        self.detect_target();
    }

    fn update(&self) {
        self.mob.update();
        if self.game_object().has_component::<StunStatusEffect>() {
            return;
        }
        self.detect_timer
            .set(self.detect_timer.get() + self.game_context().get_delta_time());
        if self.detect_timer.get() > DETECTING_INTERVAL as f32 {
            self.detect_target();
            self.detect_timer.set(0.0);
        }
        let target = self.target.borrow().clone();
        if !self.is_valid_target(target.as_deref()) {
            return;
        }
        let Some(target) = target else {
            return;
        };
        if combat_range::horizontal_edge_distance(&self.game_object(), &target)
            > (self.preferred_range + RANGE_TOLERANCE) as f64
        {
            self.move_toward_target(&target);
        }
    }

    fn on_destroy(&self) {}

    crate::component_interfaces!(Mob, Damageable, SpeedHolder, GaugeComponent, PveHealthMob);
}

impl Mob for KeepDistanceMob {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(KeepDistanceMob);
crate::impl_mob_traits!(KeepDistanceMob);
