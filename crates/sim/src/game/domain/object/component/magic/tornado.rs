//! Port of `J/game/domain/object/component/magic/Tornado.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::config::game_config;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::interval_timer::IntervalTimer;

/// A caught object with the angle and orbit radius it keeps while the tornado spins it.
struct Victim {
    object: GameObjectRef,
    angle: f32,
    orbit: f32,
}

pub struct Tornado {
    base: ComponentBase,
    direction: Cell<Option<Vector3>>,
    damage: i32,
    speed: f32,
    radius: f32,
    attack_interval: f32,
    timer: Cell<f32>,
    victims: RefCell<Vec<Victim>>,
}

impl Tornado {
    const BONUS_DAMAGE: i32 = 2;
    const HEIGHT: f32 = 5.0;
    // 1rev/s = 360deg/s
    const LIFT_SPEED: f32 = 8.0; // y-axis lift speed (units/s)
    const MIN_ORBIT_RADIUS: f32 = 0.1; // 중심 흡착 방지

    fn angular_speed() -> f32 {
        (360.0f64 * 0.017453292519943295) as f32
    }

    pub fn new(
        game_object: &GameObject,
        speed: f32,
        damage: i32,
        radius: f32,
        attack_interval: f32,
    ) -> Rc<Self> {
        let tornado = Rc::new(Self {
            base: ComponentBase::new(game_object),
            direction: Cell::new(None),
            damage,
            speed,
            radius,
            attack_interval,
            timer: Cell::new(0.0),
            victims: RefCell::new(Vec::new()),
        });
        tornado.set_target(Vector3::new(
            game_config::X_MID as f32,
            0.0,
            game_config::Y_MID as f32,
        ));
        tornado
    }

    pub fn get_direction(&self) -> Option<Vector3> {
        self.direction.get()
    }

    pub fn set_target(&self, target_position: Vector3) {
        self.direction.set(Some(
            target_position
                .subtract(self.game_object().get_position())
                .normalize(),
        ));
    }

    fn catch_airborne_enemies(&self, source: &GameObject) {
        let center = source.get_position();
        for enemy in self.game_context().get_active_game_objects() {
            let pos = enemy.get_position();
            if pos.y <= center.y || !super::can_attack(source, &enemy) {
                continue;
            }
            let distance = (center.x - pos.x).hypot(center.z - pos.z);
            let in_range = enemy
                .colliders_ref()
                .iter()
                .filter_map(|c| c.as_circle())
                .any(|circle| distance < self.radius + circle.get_radius());
            if in_range {
                self.on_collision_with_enemy(&enemy);
            }
        }
    }

    pub fn apply_damage(&self) {
        let game_object = self.game_object();
        let victims: Vec<GameObjectRef> = self
            .victims
            .borrow()
            .iter()
            .map(|victim| victim.object.clone())
            .collect();
        let damage = self.damage + Self::BONUS_DAMAGE * victims.len() as i32;
        for victim in victims {
            victim
                .get_component::<dyn Damageable>()
                .expect("NullPointerException: a tornado victim has no Damageable")
                .on_damaged(AttackInfo::new(damage, ElementType::Wind).with_attacker(&game_object));
        }
    }
}

impl Collidable for Tornado {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if other_object.get_components::<dyn Damageable>().is_empty() {
            return;
        }
        if self
            .victims
            .borrow()
            .iter()
            .any(|victim| Rc::ptr_eq(&victim.object, other_object))
        {
            return;
        }
        let center = self.game_object().get_position();
        let op = other_object.get_position();
        // 진입 시 현재 위치 기준으로 초기 각/반경 설정
        let angle = ((center.get_z() - op.get_z()) as f64)
            .atan2((center.get_x() - op.get_x()) as f64) as f32;
        let orbit = Self::MIN_ORBIT_RADIUS.max((center.x - op.x).hypot(center.z - op.z));
        if let (Some(behavior), Some(lifetime)) = (
            other_object.get_component::<dyn StunnableBehavior>(),
            self.game_object().get_component::<TimedSelfDestroyer>(),
        ) {
            behavior.set_stun(lifetime.remaining_time());
        }
        self.victims.borrow_mut().push(Victim {
            object: other_object.clone(),
            angle,
            orbit,
        });
    }
}

impl Component for Tornado {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::AreaOfEffect);
    }

    fn update(&self) {
        let Some(direction) = self.direction.get() else {
            return;
        };
        let game_object = self.game_object();
        let delta_time = self.game_context().get_delta_time();

        // 토네이도 이동
        game_object.set_position(
            game_object
                .get_position()
                .plus(direction.multiply(self.speed * delta_time)),
        );

        self.catch_airborne_enemies(&game_object);

        // 피해자들 회전 + 상승
        let center = game_object.get_position();
        let count = self.victims.borrow().len();
        for index in 0..count {
            let (victim, angle, orbit) = {
                let victims = self.victims.borrow();
                let Some(entry) = victims.get(index) else {
                    break;
                };
                (entry.object.clone(), entry.angle, entry.orbit)
            };
            // 시계방향: 각도 감소
            let angle = angle - Self::angular_speed() * delta_time;
            // XZ 궤도 위치 갱신
            let new_x = center.get_x() + (angle as f64).cos() as f32 * orbit;
            let new_z = center.get_z() + (angle as f64).sin() as f32 * orbit;
            // Y 상승
            let vp = victim.get_position();
            let new_y = if vp.get_y() < Self::HEIGHT {
                (vp.get_y() + Self::LIFT_SPEED * delta_time).min(Self::HEIGHT)
            } else {
                vp.get_y()
            };
            victim.set_position(Vector3::new(new_x, new_y, new_z));
            // 각도 갱신 저장
            if let Some(entry) = self.victims.borrow_mut().get_mut(index) {
                entry.angle = angle;
            }
        }

        // apply damage
        self.timer.set(self.timer.get() + delta_time);
        if self.timer.get() >= self.attack_interval {
            self.apply_damage();
            self.timer.set(IntervalTimer::carry_over(
                self.timer.get(),
                self.attack_interval,
                delta_time,
            ));
        }
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    #[test]
    fn airborne_enemy_is_caught_at_horizontal_range_and_stunned_for_remaining_lifetime() {
        use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
        use crate::game::domain::object::component::test_support::TestBehavior;
        use crate::game::util::collision_checker;

        let context = context();
        context.set_delta_time(0.25);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::TornadoStrike,
            Vector3::ZERO,
        );
        object.add_collider(CircleCollider::new(&object, 1.0, true));
        let lifetime = TimedSelfDestroyer::new(&object, 2.0);
        object.add_component_immediately(lifetime.clone());
        lifetime.update();
        let tornado = Tornado::new(&object, 0.0, 3, 1.0, 0.25);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(2.0, 4.0, 0.0),
        );
        enemy.add_collider(CircleCollider::new(&enemy, 0.5, false));
        enemy.add_component_immediately(RecordingDamageable::new(&enemy));
        let behavior = TestBehavior::new(&enemy);
        enemy.add_component_immediately(behavior.clone());

        enemy.set_status(crate::game::dto::Status::Idle);
        context
            .get_game_session_data()
            .push_game_object(enemy.clone());
        tornado.update();
        assert!(behavior.stuns.borrow().is_empty());
        enemy.set_position(Vector3::new(1.0, 4.0, 0.0));
        assert!(!collision_checker::is_colliding(&object, &enemy));
        tornado.update();
        tornado.update();
        assert_eq!(*behavior.stuns.borrow(), [1.75]);
        let p = enemy.get_position();
        assert!((p.x.hypot(p.z) - 1.0).abs() < 1e-5);
        assert_eq!(p.y, 5.0);
    }

    #[test]
    fn heads_for_the_middle_of_the_arena_by_default() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::TornadoStrike,
            Vector3::new(1.0, 0.0, 5.0),
        );

        let tornado = Tornado::new(&object, 2.0, 3, 2.0, 1.0);

        assert_eq!(tornado.get_direction(), Some(Vector3::RIGHT));
    }

    #[test]
    fn lifts_and_spins_a_caught_enemy_and_damages_it_with_a_bonus_per_victim() {
        let context = context();
        context.set_delta_time(0.25);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::TornadoStrike,
            Vector3::new(5.0, 0.0, 5.0),
        );
        let tornado = Tornado::new(&object, 0.0, 3, 2.0, 0.25);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(6.0, 0.0, 5.0),
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());

        tornado.on_collision_with_enemy(&enemy);
        tornado.on_collision_with_enemy(&enemy);
        tornado.update();

        // a quarter turn around the tornado, one unit out, and lifted 2 units
        let position = enemy.get_position();
        assert!((position.x - 5.0).abs() < 1e-3, "{position:?}");
        assert!((position.z - 6.0).abs() < 1e-3, "{position:?}");
        assert!((position.y - 2.0).abs() < 1e-6);
        let hits = damageable.hits.borrow();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.damage, 3 + 2);
        assert_eq!(hits[0].0.element, [ElementType::Wind].into());
    }
}
