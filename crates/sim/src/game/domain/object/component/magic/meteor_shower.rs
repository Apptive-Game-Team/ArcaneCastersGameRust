use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use crate::game::config::game_config;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Master, Status};

const FALL_TIME: f32 = 0.65;
const IMPACT_TIME: f32 = 0.2;
const PLAYER_CLEARANCE: f64 = 2.0;
const METEOR_SPACING: usize = 3;

pub struct MeteorShower {
    base: ComponentBase,
    radius: f64,
    damage: i32,
    elapsed: Cell<f32>,
    meteors: OnceCell<Vec<GameObjectRef>>,
}

impl MeteorShower {
    pub fn new(game_object: &GameObject, radius: f32, damage: i32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius: f64::from(radius),
            damage,
            elapsed: Cell::new(0.0),
            meteors: OnceCell::new(),
        })
    }

    fn covers(&self, position: Vector3) -> bool {
        let position = position.grounded();
        let source = self.game_object();
        if !(0.0..=game_config::WIDTH as f32).contains(&position.x)
            || !(0.0..=game_config::HEIGHT as f32).contains(&position.z)
            || position.distance(source.get_position().grounded()) > self.radius
        {
            return false;
        }

        let opponent = match source.get_master() {
            Master::LeftPlayer => Some(game_config::RIGHT_PLAYER_POSITION),
            Master::RightPlayer => Some(game_config::LEFT_PLAYER_POSITION),
            Master::None => None,
        };
        opponent.is_none_or(|player| position.distance(player) > PLAYER_CLEARANCE)
    }

    fn impact(&self) {
        let source = self.game_object();
        let attack =
            AttackInfo::with_elements(self.damage, source.element_total()).with_attacker(&source);
        for target in self.game_context().get_active_game_objects() {
            if target.get_master() == source.get_master()
                || target.get_type() == PrefabType::Player
                || target.is_dying()
                || !self.covers(target.get_position())
            {
                continue;
            }
            let damageables = target.get_components::<dyn Damageable>();
            if damageables.is_empty() {
                continue;
            }
            target.set_status(Status::Damaged);
            for damageable in damageables {
                damageable.on_damaged(attack.clone());
            }
        }
    }
}

impl Component for MeteorShower {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let source = self.game_object();
        source.draw_circle(
            Vector3::new(0.0, -source.get_position().y, 0.0),
            self.radius as f32,
            GizmoCategory::AreaOfEffect,
        );
        self.meteors.get_or_init(|| {
            let context = self.game_context();
            let mut meteors = Vec::new();
            for z in (1..game_config::HEIGHT).step_by(METEOR_SPACING) {
                for x in (1..game_config::WIDTH).step_by(METEOR_SPACING) {
                    let offset_x = context.rng().next_double_range(-0.65, 0.65) as f32;
                    let offset_z = context.rng().next_double_range(-0.65, 0.65) as f32;
                    let position = Vector3::new(
                        x as f32 + offset_x,
                        game_config::DROP_MAGIC_INITIAL_HEIGHT,
                        z as f32 + offset_z,
                    );
                    if self.covers(position) {
                        meteors.push(GameObject::new(
                            source.get_master(),
                            PrefabType::MeteorDrop,
                            position,
                            &context,
                        ));
                    }
                }
            }
            meteors
        });
    }

    fn update(&self) {
        let elapsed = self.elapsed.get() + self.game_context().get_delta_time();
        let previous = self.elapsed.replace(elapsed);
        let meteors = self.meteors.get().map_or(&[][..], Vec::as_slice);

        if previous < FALL_TIME {
            let height =
                game_config::DROP_MAGIC_INITIAL_HEIGHT * (1.0 - elapsed / FALL_TIME).max(0.0);
            for meteor in meteors {
                meteor.set_position(meteor.get_position().with_y(height));
            }
            if elapsed >= FALL_TIME {
                self.impact();
                for meteor in meteors {
                    meteor.set_status(Status::Attack);
                }
            }
        }

        if elapsed >= FALL_TIME + IMPACT_TIME {
            self.game_object().destroy();
        }
    }

    fn on_destroy(&self) {
        if let Some(meteors) = self.meteors.get() {
            for meteor in meteors {
                meteor.destroy();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };

    #[test]
    fn strikes_air_and_ground_once_inside_the_circle_outside_the_enemy_player_area() {
        for (owner, enemy, center_x, protected_x, outside_x, hit_x) in [
            (
                Master::LeftPlayer,
                Master::RightPlayer,
                14.0,
                16.0,
                1.0,
                6.0,
            ),
            (
                Master::RightPlayer,
                Master::LeftPlayer,
                4.0,
                2.0,
                17.0,
                12.0,
            ),
        ] {
            let context = context();
            let source = detached(
                &context,
                owner,
                PrefabType::MeteorShower,
                Vector3::new(center_x, game_config::DROP_MAGIC_INITIAL_HEIGHT, 5.0),
            );
            let shower = MeteorShower::new(&source, 12.0, 200);
            shower.start();
            let meteors = shower.meteors.get().unwrap();
            assert!(meteors.len() > 5);
            assert!(
                meteors
                    .iter()
                    .all(|meteor| shower.covers(meteor.get_position()))
            );

            let victim = |master, x, y| {
                let target = detached(
                    &context,
                    master,
                    PrefabType::FireSlime,
                    Vector3::new(x, y, 5.0),
                );
                target.set_status(Status::Idle);
                let damageable = RecordingDamageable::new(&target);
                target.add_component_immediately(damageable.clone());
                context.get_game_session_data().push_game_object(target);
                damageable
            };
            let ground = victim(enemy, hit_x, 0.0);
            let air = victim(enemy, hit_x, 3.0);
            let protected = victim(enemy, protected_x, 0.0);
            let outside = victim(enemy, outside_x, 0.0);
            let ally = victim(owner, hit_x, 0.0);

            context.set_delta_time(FALL_TIME / 2.0);
            shower.update();
            assert!(ground.hits.borrow().is_empty());
            shower.update();
            shower.update();

            assert_eq!(ground.hits.borrow().len(), 1);
            assert_eq!(air.hits.borrow().len(), 1);
            assert!(protected.hits.borrow().is_empty());
            assert!(outside.hits.borrow().is_empty());
            assert!(ally.hits.borrow().is_empty());
        }
    }
}
