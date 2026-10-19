//! Port of `J/game/domain/object/component/magic/BombSpriteBomb.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::can_attack;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct BombSpriteBomb {
    base: ComponentBase,
    damage: i32,
    fall_speed: f32,
    explosion_radius: f32,
    start_position: Cell<Option<Vector3>>,
    target_position: Cell<Option<Vector3>>,
    duration: Cell<f32>,
    elapsed: Cell<f32>,
    exploded: Cell<bool>,
}

impl BombSpriteBomb {
    pub fn new(
        game_object: &GameObject,
        damage: i32,
        fall_speed: f32,
        explosion_radius: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            damage,
            fall_speed,
            explosion_radius,
            start_position: Cell::new(None),
            target_position: Cell::new(None),
            duration: Cell::new(0.0),
            elapsed: Cell::new(0.0),
            exploded: Cell::new(false),
        })
    }

    pub fn set_target(&self, target_position: Vector3) {
        let start_position = self.game_object().get_position();
        let target_position = target_position.grounded();
        self.start_position.set(Some(start_position));
        self.target_position.set(Some(target_position));
        self.duration
            .set(0.1f32.max(start_position.distance(target_position) as f32 / self.fall_speed));
    }

    fn explode(&self) {
        if self.exploded.get() {
            return;
        }
        self.exploded.set(true);
        let game_object = self.game_object();
        let context = self.game_context();
        game_object.set_status(Status::Attack);
        GameObject::new(
            game_object.get_master(),
            PrefabType::BombSpriteExplosion,
            game_object.get_position(),
            &context,
        );

        let attack_info = AttackInfo::with_elements(self.damage, game_object.element_total())
            .with_attacker(&game_object);
        for nearby_object in context.overlap_sphere_all_of(&game_object, self.explosion_radius) {
            if !nearby_object.is_active() || !can_attack(&game_object, &nearby_object) {
                continue;
            }
            let damageables = nearby_object.get_components::<dyn Damageable>();
            if damageables.is_empty() {
                continue;
            }
            nearby_object.set_status(Status::Damaged);
            for damageable in damageables {
                damageable.on_damaged(attack_info.clone());
            }
        }
        game_object.destroy();
    }
}

impl Component for BombSpriteBomb {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let (Some(start_position), Some(target_position)) =
            (self.start_position.get(), self.target_position.get())
        else {
            return;
        };
        if self.exploded.get() {
            return;
        }

        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        let progress = (self.elapsed.get() / self.duration.get()).clamp(0.0, 1.0);
        self.game_object()
            .set_position(Vector3::lerp(start_position, target_position, progress));
        if progress >= 1.0 {
            self.explode();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{FixedPhysics, context};
    use crate::game::dto::Master;

    fn object(
        context: &crate::game::service::game_context::GameContext,
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> crate::game::domain::object::game_object::GameObjectRef {
        let object = GameObject::new(master, prefab_type, position, context);
        object.set_status(Status::Idle);
        object
    }

    // J/.../component/magic/BombSpriteBombTest.java
    #[test]
    fn explodes_at_ground_target_and_damages_enemies_only() {
        let context = context();
        context.set_delta_time(0.25);
        let bomb = object(
            &context,
            Master::LeftPlayer,
            PrefabType::BombSpriteBomb,
            Vector3::new(0.0, 2.0, 0.0),
        );
        bomb.set_element(ElementType::Wind);
        let enemy = object(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 0.0),
        );
        let enemy_mob = DummyMob::new(&enemy, 100);
        enemy.add_component_immediately(enemy_mob.clone());
        let ally = object(
            &context,
            Master::LeftPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 1.0),
        );
        let ally_mob = DummyMob::new(&ally, 100);
        ally.add_component_immediately(ally_mob.clone());
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([bomb.clone(), enemy.clone(), ally.clone()]);
        context.set_physics(physics);

        let component = BombSpriteBomb::new(&bomb, 40, 10.0, 3.0);
        component.set_target(Vector3::ZERO);
        let before = context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .len();
        component.update();

        assert_eq!(enemy_mob.get_hp(), 60);
        assert_eq!(ally_mob.get_hp(), 100);
        assert!(bomb.is_destroyed());
        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(created.len(), before + 1);
        assert_eq!(
            created.last().unwrap().get_type(),
            PrefabType::BombSpriteExplosion
        );
    }
}
