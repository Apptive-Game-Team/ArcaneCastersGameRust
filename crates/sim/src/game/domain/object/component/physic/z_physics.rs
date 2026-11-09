//! Port of `J/game/domain/object/component/physic/ZPhysics.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::game::config::game_config;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::java_math;
use crate::game::util::source_key::SourceKey;

/// Height: hovering at a fixed height, or falling under gravity with fall damage.
/// `PhysicSystem` calls [`apply_hover`](Self::apply_hover) or
/// [`apply_z_force`](Self::apply_z_force) at the end of every frame.
#[derive(Debug)]
pub struct ZPhysics {
    base: ComponentBase,
    y_velocity: Cell<f32>,
    ground_y: Cell<f32>,
    gravity: Cell<f32>,
    floating_velocity: f32,

    hover_y: f32,
    is_hover: bool,
    // an identity set in Java
    hover_locks: RefCell<Vec<SourceKey>>,
    fall_threshold: Cell<f32>,
    fall_damage_velocity_unit: Cell<f32>,
}

impl ZPhysics {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self::build(game_object, 0.0, false))
    }

    pub fn with_hover(game_object: &GameObject, hover_y: f32) -> Rc<Self> {
        Rc::new(Self::build(game_object, hover_y, true))
    }

    /// 강하 후 복귀가 공격 주기를 늦추는 유닛은 상승속도를 별도로 지정한다.
    pub fn with_hover_velocity(
        game_object: &GameObject,
        hover_y: f32,
        floating_velocity: f32,
    ) -> Rc<Self> {
        let mut physics = Self::build(game_object, hover_y, true);
        physics.floating_velocity = floating_velocity;
        Rc::new(physics)
    }

    fn build(game_object: &GameObject, hover_y: f32, is_hover: bool) -> Self {
        Self {
            base: ComponentBase::new(game_object),
            y_velocity: Cell::new(0.0),
            ground_y: Cell::new(0.0),
            gravity: Cell::new(game_config::GRAVITY_ACCEL),
            floating_velocity: game_config::DEFAULT_FLOATING_VELOCITY,
            hover_y,
            is_hover,
            hover_locks: RefCell::new(Vec::new()),
            fall_threshold: Cell::new(game_config::FALL_THRESHOLD),
            fall_damage_velocity_unit: Cell::new(game_config::FALL_THRESHOLD_VELOCITY),
        }
    }

    pub fn get_ground_y(&self) -> f32 {
        self.ground_y.get()
    }

    pub fn set_ground_y(&self, ground_y: f32) {
        self.ground_y.set(ground_y);
    }

    pub fn get_gravity(&self) -> f32 {
        self.gravity.get()
    }

    pub fn set_gravity(&self, gravity: f32) {
        self.gravity.set(gravity);
    }

    pub fn set_fall_threshold(&self, fall_threshold: f32) {
        self.fall_threshold.set(fall_threshold);
    }

    pub fn set_fall_damage_velocity_unit(&self, unit: f32) {
        self.fall_damage_velocity_unit.set(unit);
    }

    pub fn add_impulse_z(&self, force: f32) {
        self.y_velocity.set(self.y_velocity.get() + force);
    }

    pub fn can_hover(&self) -> bool {
        self.is_hover && self.hover_locks.borrow().is_empty()
    }

    /// an aerial object keeps itself above the ground by hovering, so it has to fall down when it dies
    pub fn is_aerial(&self) -> bool {
        self.is_hover && self.hover_y > self.ground_y.get()
    }

    pub fn lock_hover(&self, source: SourceKey) {
        let mut locks = self.hover_locks.borrow_mut();
        if !locks.contains(&source) {
            locks.push(source);
        }
    }

    pub fn unlock_hover(&self, source: SourceKey) {
        self.hover_locks.borrow_mut().retain(|lock| *lock != source);
    }

    pub fn apply_hover(&self) {
        let game_object = self.game_object();
        let p = game_object.get_position();
        let cur_y = p.y;
        if cur_y != self.hover_y {
            let delta_z = self.floating_velocity * self.game_context().get_delta_time();

            if (cur_y - self.hover_y).abs() < delta_z {
                game_object.set_position(Vector3::new(p.x, self.hover_y, p.z));
            } else {
                let direction = java_math::signum_f32(self.hover_y - cur_y);
                game_object.set_position(Vector3::new(p.x, cur_y + delta_z * direction, p.z));
            }
        }
    }

    pub fn apply_z_force(&self) {
        let dt = self.game_context().get_delta_time();

        self.y_velocity
            .set(self.y_velocity.get() - self.gravity.get() * dt);

        let game_object = self.game_object();
        let p = game_object.get_position();
        let cur_y = p.y;
        let mut y = p.y + self.y_velocity.get() * dt;

        let ground_y = self.ground_y.get();
        if y < ground_y {
            y = ground_y;
            let y_velocity = self.y_velocity.get();
            if y_velocity < 0.0 && (p.y - ground_y).abs() > self.fall_threshold.get() {
                let fall_damage = ((y_velocity.abs() / self.fall_damage_velocity_unit.get()) as f64)
                    .floor() as i32;
                if let Some(mob) = game_object.get_component::<dyn Mob>() {
                    mob.apply_damage(AttackInfo::new(fall_damage, ElementType::None));
                }
            }
            self.y_velocity.set(0.0);
        }
        if cur_y != y {
            game_object.set_position(Vector3::new(p.x, y, p.z));
        }
    }
}

impl Component for ZPhysics {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
}
