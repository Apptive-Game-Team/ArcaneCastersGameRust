//! Port of `J/game/domain/object/component/mob/AerialDeathFall.java`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::mob::{self, Mob};
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::dto::Status;
use crate::game::util::source_key::SourceKey;

const GROUND_THRESHOLD: f32 = 0.01;

pub struct AerialDeathFall {
    base: ComponentBase,
    mob: Weak<dyn Mob>,
    z_physics: Rc<ZPhysics>,
    landed: Cell<bool>,
}

impl AerialDeathFall {
    /// Returns true when the death is deferred until the mob lands, false for ground mobs.
    pub fn try_start(mob: &Rc<dyn Mob>) -> bool {
        if !mob.falls_on_death() {
            return false;
        }

        let game_object = mob.mob_base().game_object();
        let Some(z_physics) = game_object.get_component::<ZPhysics>() else {
            return false;
        };
        if !z_physics.is_aerial() {
            return false;
        }
        if game_object.get_position().y - z_physics.get_ground_y() <= GROUND_THRESHOLD {
            return false;
        }

        game_object.set_status(Status::Dying);
        game_object.add_component(Rc::new(Self {
            base: ComponentBase::new(&game_object),
            mob: Rc::downgrade(mob),
            z_physics,
            landed: Cell::new(false),
        }));
        true
    }
}

impl Component for AerialDeathFall {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn is_active_while_dying(&self) -> bool {
        true
    }

    fn start(&self) {
        // stop hovering so the physics system applies gravity instead
        self.z_physics.lock_hover(SourceKey::of(self));
    }

    fn update(&self) {
        if self.landed.get() {
            return;
        }
        if self.game_object().get_position().y - self.z_physics.get_ground_y() > GROUND_THRESHOLD {
            return;
        }

        self.landed.set(true);
        if let Some(mob) = self.mob.upgrade() {
            mob::complete_death(mob.as_ref());
        }
    }

    // onDestroy: the hover lock is intentionally kept: the object is removed right after landing
}
