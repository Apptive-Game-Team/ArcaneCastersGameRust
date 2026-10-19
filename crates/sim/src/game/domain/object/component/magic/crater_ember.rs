//! Port of `J/game/domain/object/component/magic/CraterEmber.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Master, Status};

use super::provisional_mob::mob_damageables;

pub struct CraterEmber {
    base: ComponentBase,
    damage: i32,
    max_travel_distance: f32,
    start_position: Cell<Vector3>,
    horizontal_direction: Cell<Vector3>,
    landing_position: Cell<Vector3>,
    travel_duration: Cell<f32>,
    elapsed: Cell<f32>,
    resolved: Cell<bool>,
}

impl CraterEmber {
    const MIN_TRAVEL_DISTANCE: f32 = 1.0;
    const HORIZONTAL_SPEED: f32 = 4.0;
    const ARC_PEAK_HEIGHT: f32 = 3.0;

    pub fn new(game_object: &GameObject, damage: i32, max_travel_distance: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            damage,
            max_travel_distance: Self::MIN_TRAVEL_DISTANCE.max(max_travel_distance),
            start_position: Cell::new(Vector3::ZERO),
            horizontal_direction: Cell::new(Vector3::ZERO),
            landing_position: Cell::new(Vector3::ZERO),
            travel_duration: Cell::new(0.0),
            elapsed: Cell::new(0.0),
            resolved: Cell::new(false),
        })
    }

    fn land(&self) {
        self.resolved.set(true);
        let game_object = self.game_object();
        let landing_position = self.landing_position.get();
        game_object.set_position(Vector3::new(
            landing_position.get_x(),
            0.0,
            landing_position.get_z(),
        ));
        GameObject::new(
            Master::None,
            PrefabType::FireField,
            game_object.get_position(),
            &self.game_context(),
        );
        game_object.destroy();
    }

    fn is_enemy_summon(&self, other_object: &GameObjectRef) -> bool {
        let game_object = self.game_object();
        if Rc::ptr_eq(other_object, &game_object) {
            return false;
        }
        if other_object.get_master() == game_object.get_master() {
            return false;
        }
        other_object.has_component::<dyn Mob>()
    }
}

impl Collidable for CraterEmber {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if self.resolved.get() || !self.is_enemy_summon(other_object) {
            return;
        }
        // getComponent(Mob.class).onDamaged: the first Mob component
        let Some(mob) = mob_damageables(other_object).into_iter().next() else {
            return;
        };
        let game_object = self.game_object();
        other_object.set_status(Status::Damaged);
        mob.on_damaged(
            AttackInfo::with_elements(self.damage, game_object.element_total())
                .with_attacker(&game_object),
        );
        self.resolved.set(true);
        game_object.destroy();
    }
}

impl Component for CraterEmber {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let start_position = self.game_object().get_position();
        self.start_position.set(start_position);
        let context = self.game_context();
        let (angle, distance) = {
            let mut rng = context.rng();
            let angle = rng.next_double_range(0.0, std::f64::consts::PI * 2.0);
            let distance =
                rng.next_float_range(Self::MIN_TRAVEL_DISTANCE, self.max_travel_distance);
            (angle, distance)
        };
        let horizontal_direction = Vector3::new(angle.cos() as f32, 0.0, angle.sin() as f32);
        self.horizontal_direction.set(horizontal_direction);
        self.landing_position
            .set(start_position.plus(horizontal_direction.multiply(distance)));
        self.travel_duration.set(distance / Self::HORIZONTAL_SPEED);
    }

    fn update(&self) {
        if self.resolved.get() {
            return;
        }

        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        if self.elapsed.get() >= self.travel_duration.get() {
            self.land();
            return;
        }

        let horizontal_distance = Self::HORIZONTAL_SPEED * self.elapsed.get();
        let progress = self.elapsed.get() / self.travel_duration.get();
        let y = 4.0 * Self::ARC_PEAK_HEIGHT * progress * (1.0 - progress);
        let next_position = self.start_position.get().plus(
            self.horizontal_direction
                .get()
                .multiply(horizontal_distance),
        );
        self.game_object().set_position(Vector3::new(
            next_position.get_x(),
            y.max(0.0),
            next_position.get_z(),
        ));
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};

    #[test]
    fn flies_an_arc_then_lands_on_the_ground_and_leaves_a_neutral_fire_field() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::CraterEmber,
            Vector3::new(5.0, 0.0, 5.0),
        );
        let ember = CraterEmber::new(&object, 3, 4.0);
        ember.start();
        let landing = ember.landing_position.get();
        let duration = ember.travel_duration.get();
        assert!(duration > 0.0);

        context.set_delta_time(duration / 2.0);
        ember.update();
        assert!(
            (object.get_position().y - 3.0).abs() < 0.001,
            "peak of the arc"
        );

        ember.update();

        assert!(object.is_destroyed());
        assert_eq!(
            object.get_position(),
            Vector3::new(landing.x, 0.0, landing.z)
        );
        let fields = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].get_type(), PrefabType::FireField);
        assert_eq!(fields[0].get_master(), Master::None);
    }

    #[test]
    fn the_landing_point_is_between_the_minimum_and_maximum_travel_distance() {
        for _ in 0..20 {
            let context = context();
            let object = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::CraterEmber,
                Vector3::ZERO,
            );
            let ember = CraterEmber::new(&object, 3, 4.0);
            ember.start();
            let distance = ember.landing_position.get().distance(Vector3::ZERO);
            assert!((1.0..=4.0001).contains(&distance), "{distance}");
        }
    }

    #[test]
    fn damages_the_first_enemy_mob_it_hits_and_does_not_land() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::CraterEmber,
            Vector3::ZERO,
        );
        let ember = CraterEmber::new(&object, 3, 4.0);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        enemy.add_component_immediately(TestMob::new(&enemy, 10, 1.0));

        ember.on_collision_with_enemy(&enemy);
        ember.update();

        assert!(object.is_destroyed());
        assert_eq!(enemy.get_status(), Status::Damaged);
        assert!(
            context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .is_empty()
        );
    }
}
