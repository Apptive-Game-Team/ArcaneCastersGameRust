//! Port of `J/game/domain/object/component/magic/MindControlShot.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Master, Status};

/// Marker for the mob classes a `MindControlShot` never takes over: `PlayerHealthComponent`,
/// `Cannon`, `ManaWellMob`, `HealingTotem` and `Turret`. It is not `FrenzyImmune`: that list also holds
/// `PVEBossMob`, which a mind control shot does take over in Java. The mob track lists this trait
/// in `component_interfaces!` of those five classes.
pub trait MindControlImmune {}

pub struct MindControlShot {
    base: ComponentBase,
    speed: f32,
    remaining: Cell<f32>,
    direction: Cell<Option<Vector3>>,
}

impl MindControlShot {
    pub fn new(game_object: &GameObject, speed: f32, range: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            speed,
            remaining: Cell::new(range),
            direction: Cell::new(None),
        })
    }

    pub fn set_target(&self, target_position: Vector3) {
        self.direction.set(Some(
            target_position
                .subtract(self.game_object().get_position())
                .normalize(),
        ));
    }

    fn is_controllable_enemy_summon(&self, other_object: &GameObjectRef) -> bool {
        let game_object = self.game_object();
        if Rc::ptr_eq(other_object, &game_object) {
            return false;
        }
        if other_object.get_master() == game_object.get_master() {
            return false;
        }
        if other_object.get_master() == Master::None {
            return false;
        }
        if !other_object.has_component::<dyn Mob>() {
            return false;
        }
        !other_object.has_component::<dyn MindControlImmune>()
    }

    fn opposite(master: Master) -> Master {
        if master == Master::LeftPlayer {
            Master::RightPlayer
        } else {
            Master::LeftPlayer
        }
    }
}

impl Collidable for MindControlShot {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if !self.is_controllable_enemy_summon(other_object) {
            return;
        }
        other_object.set_master(Self::opposite(other_object.get_master()));
        other_object.set_status(Status::Idle);
        self.game_object().destroy();
    }
}

impl Component for MindControlShot {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let Some(direction) = self.direction.get() else {
            return;
        };
        let game_object = self.game_object();
        // 사거리 끝에서 충돌을 한 번 판정한 뒤 다음 프레임에 제거한다.
        if self.remaining.get() <= 0.0 || direction == Vector3::ZERO {
            game_object.destroy();
            return;
        }
        let step = (self.speed * self.game_context().get_delta_time()).min(self.remaining.get());
        self.remaining.set(self.remaining.get() - step);
        game_object.set_position(game_object.get_position().plus(direction.multiply(step)));
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    struct Immune {
        base: ComponentBase,
    }

    impl MindControlImmune for Immune {}

    impl Component for Immune {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(MindControlImmune);
    }

    fn enemy(context: &crate::game::service::game_context::GameContext) -> GameObjectRef {
        let target = detached(
            context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        target.add_component_immediately(TestMob::new(&target, 10, 1.0));
        target
    }

    #[test]
    fn stops_at_range_even_on_long_frames_and_expires_after_collision_check() {
        let context = context();
        context.set_delta_time(0.75);
        let start = Vector3::new(14.0, 0.0, 2.0);
        let object = detached(&context, Master::RightPlayer, PrefabType::WillOWisp, start);
        let shot = MindControlShot::new(&object, 5.0, 6.0);
        shot.set_target(Vector3::new(2.0, 0.0, 2.0));
        shot.update();
        assert_eq!(object.get_position().x, 10.25);
        shot.update();
        assert_eq!(object.get_position().x, 8.0);
        assert!(!object.is_destroyed());
        shot.update();
        assert!(object.is_destroyed());
    }

    #[test]
    fn flips_an_enemy_summon_to_the_caster_s_opponent_side_and_vanishes() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WillOWisp,
            Vector3::ZERO,
        );
        let shot = MindControlShot::new(&shot_object, 3.0, 6.0);
        let target = enemy(&context);
        target.set_status(Status::Attack);

        shot.on_collision_with_enemy(&target);

        assert_eq!(target.get_master(), Master::LeftPlayer);
        assert_eq!(target.get_status(), Status::Idle);
        assert!(shot_object.is_destroyed());
    }

    #[test]
    fn leaves_immune_classes_neutral_objects_and_non_mobs_alone() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WillOWisp,
            Vector3::ZERO,
        );
        let shot = MindControlShot::new(&shot_object, 3.0, 6.0);

        let immune = enemy(&context);
        immune.add_component_immediately(Rc::new(Immune {
            base: ComponentBase::new(&immune),
        }));
        let neutral = detached(&context, Master::None, PrefabType::FireSlime, Vector3::ZERO);
        neutral.add_component_immediately(TestMob::new(&neutral, 10, 1.0));
        let not_a_mob = detached(
            &context,
            Master::RightPlayer,
            PrefabType::Wall,
            Vector3::ZERO,
        );

        for target in [&immune, &neutral, &not_a_mob] {
            shot.on_collision_with_enemy(target);
        }

        assert_eq!(immune.get_master(), Master::RightPlayer);
        assert_eq!(neutral.get_master(), Master::None);
        assert_eq!(not_a_mob.get_master(), Master::RightPlayer);
        assert!(!shot_object.is_destroyed());
    }
}
