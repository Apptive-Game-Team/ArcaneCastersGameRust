//! Port of `J/game/domain/object/component/magic/PushShot.java`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use super::shot::{Shot, ShotConfig, ShotTarget};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::physic::timed_mass_push::TimedMassPush;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct PushShot {
    shot: Shot,
    damaged_target_ids: RefCell<HashSet<i32>>,
}

impl PushShot {
    const PUSH_DURATION: f32 = 0.5;

    pub fn new(game_object: &GameObject, config: ShotConfig) -> Rc<Self> {
        Rc::new(Self {
            shot: Shot::build(game_object, config),
            damaged_target_ids: RefCell::new(HashSet::new()),
        })
    }
}

impl ShotTarget for PushShot {
    fn set_target(&self, target_position: Vector3) {
        self.shot.set_target(target_position);
    }
}

impl DirectionalShot for PushShot {
    fn get_direction(&self) -> Option<Vector3> {
        self.shot.get_direction()
    }
}

impl Collidable for PushShot {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let game_object = self.game_object();
        if Rc::ptr_eq(other_object, &game_object) {
            return;
        }
        if other_object.get_master() == game_object.get_master() {
            return;
        }
        let damageables = other_object.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }

        let direction = self.shot.get_direction();
        if direction.is_some() {
            TimedMassPush::apply(
                Some(other_object),
                Some(&game_object),
                direction,
                self.shot.speed,
                Self::PUSH_DURATION,
            );
        }
        if !self
            .damaged_target_ids
            .borrow_mut()
            .insert(other_object.get_id())
        {
            return;
        }

        let info = AttackInfo::with_elements(self.shot.damage, game_object.element_total())
            .with_attacker(&game_object);
        other_object.set_status(Status::Damaged);
        for damageable in damageables {
            damageable.on_damaged(info.clone());
        }
    }
}

impl Component for PushShot {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.shot)
    }

    fn start(&self) {
        self.shot.start();
    }

    fn update(&self) {
        self.shot.update();
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    // J/.../component/magic/PushShotTest.java
    #[test]
    fn refreshes_mass_scaled_push_but_damages_only_once() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::TideCall,
            Vector3::ZERO,
        );
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        target.add_component_immediately(RigidBody::new(&target, 10));

        let push_shot = PushShot::new(
            &shot_object,
            ShotConfig {
                damage: 4,
                speed: 3.0,
                range: 18.0,
            },
        );
        push_shot.set_target(Vector3::RIGHT);
        push_shot.on_collision_with_enemy(&target);
        push_shot.on_collision_with_enemy(&target);

        assert_eq!(damageable.hits.borrow().len(), 1);
        let pushes = target.get_components_to_add_of::<TimedMassPush>();
        assert_eq!(pushes.len(), 1);
    }
}
