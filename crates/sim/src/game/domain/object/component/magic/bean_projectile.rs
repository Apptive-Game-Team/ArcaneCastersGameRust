//! Port of `J/game/domain/object/component/magic/BeanProjectile.java`.
//!
//! A bean fired by a bean shooter. It flies in a straight line along the ground, deals its damage
//! to the first grounded enemy it touches, and disappears. Aerial objects and allies are passed
//! through, and a bean that has flown `max_distance` without hitting anything is destroyed.

use std::cell::Cell;
use std::rc::Rc;

use super::can_attack;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct BeanProjectile {
    base: ComponentBase,
    speed: f32,
    direction: Cell<Option<Vector3>>,
    origin: Cell<Vector3>,
    damage: Cell<i32>,
    max_distance: Cell<f32>,
    spent: Cell<bool>,
}

impl BeanProjectile {
    pub fn new(game_object: &GameObject, speed: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            speed,
            direction: Cell::new(None),
            origin: Cell::new(Vector3::ZERO),
            damage: Cell::new(0),
            max_distance: Cell::new(0.0),
            spent: Cell::new(false),
        })
    }

    /// Aims the bean at `target_position` and hands it the shooter's damage. The origin is taken
    /// here because the bean is created at the shooter and this runs before its first update.
    pub fn launch(&self, target_position: Vector3, damage: i32, max_distance: f32) {
        let position = self.game_object().get_position();
        self.origin.set(position);
        self.direction.set(Some(
            target_position.subtract(position).grounded().normalize(),
        ));
        self.damage.set(damage);
        self.max_distance.set(max_distance);
    }
}

impl Component for BeanProjectile {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);

    fn update(&self) {
        let Some(direction) = self.direction.get() else {
            return;
        };
        if self.spent.get() {
            return;
        }

        let game_object = self.game_object();
        let delta_time = self.game_context().get_delta_time();
        game_object.set_position(
            game_object
                .get_position()
                .plus(direction.multiply(self.speed * delta_time)),
        );

        if game_object.get_position().distance(self.origin.get()) >= self.max_distance.get() as f64
        {
            self.spent.set(true);
            game_object.destroy();
        }
    }
}

impl Collidable for BeanProjectile {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let game_object = self.game_object();
        if self.spent.get()
            || !other_object.is_active()
            || !can_attack(&game_object, other_object)
            || TargetMask::of(other_object) != TargetMask::Ground.bit()
        {
            return;
        }

        let damageables = other_object.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }

        self.spent.set(true);
        game_object.set_status(Status::Attack);
        other_object.set_status(Status::Damaged);
        let attack_info = AttackInfo::with_elements(self.damage.get(), game_object.element_total())
            .with_attacker(&game_object);
        for damageable in damageables {
            damageable.on_damaged(attack_info.clone());
        }
        game_object.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/BeanProjectileTest.java
    const AERIAL_HEIGHT: f32 = 5.0;

    struct Fixture {
        context: Rc<GameContext>,
        bean: GameObjectRef,
        projectile: Rc<BeanProjectile>,
    }

    fn set_up() -> Fixture {
        let context = context();
        context.set_delta_time(0.5);
        let bean = object(
            &context,
            Master::LeftPlayer,
            PrefabType::Bean,
            Vector3::ZERO,
        );
        bean.set_element(ElementType::Nature);
        let projectile = BeanProjectile::new(&bean, 4.0);
        bean.add_component_immediately(projectile.clone());
        Fixture {
            context,
            bean,
            projectile,
        }
    }

    fn object(
        context: &GameContext,
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> GameObjectRef {
        let object = detached(context, master, prefab_type, position);
        object.set_status(Status::Idle);
        object
    }

    fn add_mob(object: &GameObjectRef) -> Rc<DummyMob> {
        let mob = DummyMob::new(object, 100);
        object.add_component_immediately(mob.clone());
        mob
    }

    #[test]
    fn damages_ground_enemy_once_and_destroys_itself() {
        let fixture = set_up();
        let enemy = object(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(3.0, 0.0, 0.0),
        );
        let enemy_mob = add_mob(&enemy);
        fixture.projectile.launch(enemy.get_position(), 30, 9.0);

        fixture.projectile.on_collision_with_enemy(&enemy);
        fixture.projectile.on_collision_with_enemy(&enemy);

        assert_eq!(enemy_mob.get_hp(), 70);
        assert!(fixture.bean.is_destroyed());
    }

    #[test]
    fn passes_through_air_enemy_and_ally() {
        let fixture = set_up();
        let air_enemy = object(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, AERIAL_HEIGHT, 0.0),
        );
        let air_mob = add_mob(&air_enemy);
        let ally = object(
            &fixture.context,
            Master::LeftPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 1.0),
        );
        let ally_mob = add_mob(&ally);
        fixture
            .projectile
            .launch(Vector3::new(3.0, 0.0, 0.0), 30, 9.0);

        fixture.projectile.on_collision_with_enemy(&air_enemy);
        fixture.projectile.on_collision_with_enemy(&ally);

        assert_eq!(air_mob.get_hp(), 100);
        assert_eq!(ally_mob.get_hp(), 100);
        assert!(!fixture.bean.is_destroyed());
    }

    #[test]
    fn flies_toward_target_at_its_speed() {
        let fixture = set_up();
        fixture
            .projectile
            .launch(Vector3::new(10.0, 0.0, 0.0), 30, 9.0);

        fixture.projectile.update();

        assert_eq!(fixture.bean.get_position().get_x(), 2.0);
    }

    #[test]
    fn destroys_itself_after_max_distance() {
        let fixture = set_up();
        fixture
            .projectile
            .launch(Vector3::new(10.0, 0.0, 0.0), 30, 3.0);

        fixture.projectile.update();
        assert!(!fixture.bean.is_destroyed());
        fixture.projectile.update();

        assert!(fixture.bean.is_destroyed());
    }
}
