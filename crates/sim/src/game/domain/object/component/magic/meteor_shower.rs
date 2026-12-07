use std::cell::Cell;
use std::rc::Rc;

use crate::game::config::game_config;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

const PLAYER_CLEARANCE: f64 = 2.0;
const OPENING_RADIUS: f64 = 3.0;
const OPENING_METEORS: usize = 8;
const METEORS_PER_BURST: usize = 4;

pub struct MeteorShower {
    base: ComponentBase,
    radius: f64,
    burst_interval: f32,
    elapsed: Cell<f32>,
    remaining: Cell<usize>,
}

impl MeteorShower {
    pub fn new(game_object: &GameObject, radius: f32, count: i32, burst_interval: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius: f64::from(radius),
            burst_interval: burst_interval.max(0.05),
            elapsed: Cell::new(0.0),
            remaining: Cell::new(count.max(0) as usize),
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

    fn scattered_position(&self) -> Option<Vector3> {
        let center = self.game_object().get_position().grounded();
        let context = self.game_context();
        for _ in 0..24 {
            let angle = context.rng().next_double_range(0.0, std::f64::consts::TAU);
            let distance = self.radius * context.rng().next_double().sqrt();
            let position = center.plus_xyz(
                (distance * angle.cos()) as f32,
                0.0,
                (distance * angle.sin()) as f32,
            );
            if self.covers(position) {
                return Some(position);
            }
        }
        self.covers(center).then_some(center)
    }

    fn spawn_meteor(&self, position: Vector3) {
        GameObject::new(
            self.game_object().get_master(),
            PrefabType::MeteorDrop,
            position.with_y(game_config::DROP_MAGIC_INITIAL_HEIGHT),
            &self.game_context(),
        );
    }
}

impl Component for MeteorShower {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let source = self.game_object();
        let center = source.get_position().grounded();
        source.draw_circle(
            Vector3::new(0.0, -source.get_position().y, 0.0),
            self.radius as f32,
            GizmoCategory::SpawnArea,
        );
        // 조준점 주변에는 첫 운석을 모으고, 나머지는 원 전체에 흩뿌린다.
        let context = self.game_context();
        let targets = context.get_active_game_objects();
        let opening = targets.iter().filter_map(|target| {
            let position = target.get_position().grounded();
            (target.get_master() != source.get_master()
                && target.get_type() != PrefabType::Player
                && !target.is_dying()
                && target.has_component::<dyn Damageable>()
                && position.distance(center) <= OPENING_RADIUS
                && self.covers(position))
            .then_some(position)
        });
        for position in opening.take(self.remaining.get().min(OPENING_METEORS)) {
            self.spawn_meteor(position);
            self.remaining.set(self.remaining.get() - 1);
        }
    }

    fn update(&self) {
        let mut elapsed = self.elapsed.get() + self.game_context().get_delta_time();
        let mut remaining = self.remaining.get();
        while remaining > 0 && elapsed >= self.burst_interval {
            let burst = remaining.min(METEORS_PER_BURST);
            for _ in 0..burst {
                if let Some(position) = self.scattered_position() {
                    self.spawn_meteor(position);
                }
            }
            remaining -= burst;
            elapsed -= self.burst_interval;
        }
        self.elapsed.set(elapsed);
        self.remaining.set(remaining);
        if remaining == 0 {
            self.game_object().destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};

    #[test]
    fn spawns_separate_bursts_inside_the_aim_circle_and_away_from_the_opposing_player() {
        for (owner, center_x, protected_x, outside_x) in [
            (Master::LeftPlayer, 14.0, 17.0, 1.0),
            (Master::RightPlayer, 4.0, 1.0, 17.0),
        ] {
            let context = context();
            let source = detached(
                &context,
                owner,
                PrefabType::MeteorShower,
                Vector3::new(center_x, 10.0, 5.0),
            );
            let shower = MeteorShower::new(&source, 12.0, 48, 0.2);
            shower.start();
            context.set_delta_time(0.2);
            shower.update();
            assert_eq!(
                context
                    .get_game_session_data()
                    .game_objects_to_add_snapshot()
                    .len(),
                4
            );
            for _ in 0..11 {
                shower.update();
            }
            let meteors = context
                .get_game_session_data()
                .game_objects_to_add_snapshot();
            assert_eq!(meteors.len(), 48);
            assert!(meteors.iter().all(|meteor| {
                meteor.get_type() == PrefabType::MeteorDrop && shower.covers(meteor.get_position())
            }));
            assert!(!shower.covers(Vector3::new(protected_x, 0.0, 5.0)));
            assert!(!shower.covers(Vector3::new(outside_x, 0.0, 5.0)));
            assert!(source.is_destroyed());
        }
    }
}
