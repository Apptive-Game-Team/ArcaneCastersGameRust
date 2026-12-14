//! Port of `J/game/domain/object/component/magic/WindBladeShot.java`.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use super::shot::{Shot, ShotConfig, ShotTarget};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Master, Status};

pub struct WindBladeShot {
    shot: Shot,
    pierced_target_ids: RefCell<HashSet<i32>>,
    current_damage: Cell<i32>,
}

impl WindBladeShot {
    const DAMAGE_DECAY_NUMERATOR: i32 = 2;
    const DAMAGE_DECAY_DENOMINATOR: i32 = 3;

    pub fn new(game_object: &GameObject, config: ShotConfig) -> Rc<Self> {
        Rc::new(Self {
            shot: Shot::build(game_object, config),
            pierced_target_ids: RefCell::new(HashSet::new()),
            current_damage: Cell::new(config.damage),
        })
    }
}

impl ShotTarget for WindBladeShot {
    fn set_target(&self, target_position: Vector3) {
        self.shot.set_target(target_position);
    }
}

impl DirectionalShot for WindBladeShot {
    fn get_direction(&self) -> Option<Vector3> {
        self.shot.get_direction()
    }
}

impl Collidable for WindBladeShot {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let game_object = self.game_object();
        if Rc::ptr_eq(other_object, &game_object) {
            return;
        }
        if self
            .pierced_target_ids
            .borrow()
            .contains(&other_object.get_id())
        {
            return;
        }
        let owner = game_object.get_master();
        if owner != Master::None && other_object.get_master() == owner {
            return;
        }
        let damageables = other_object.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }

        self.pierced_target_ids
            .borrow_mut()
            .insert(other_object.get_id());
        other_object.set_status(Status::Damaged);
        let attack_info =
            AttackInfo::with_elements(self.current_damage.get(), game_object.element_total())
                .with_attacker(&game_object);
        for damageable in damageables {
            damageable.on_damaged(attack_info.clone());
        }
        self.current_damage.set(
            self.current_damage.get() * Self::DAMAGE_DECAY_NUMERATOR
                / Self::DAMAGE_DECAY_DENOMINATOR,
        );
    }
}

impl Component for WindBladeShot {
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
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    // J/.../component/magic/WindBladeShotTest.java
    #[test]
    fn damages_target_without_applying_knockback() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WindBlade,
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

        WindBladeShot::new(
            &shot_object,
            ShotConfig {
                damage: 9,
                speed: 5.0,
                range: 18.0,
            },
        )
        .on_collision_with_enemy(&target);

        assert_eq!(damageable.hits.borrow().len(), 1);
        assert!(target.get_components_to_add().is_empty());
    }

    #[test]
    fn each_pierced_target_takes_two_thirds_of_the_last_hit() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WindBlade,
            Vector3::ZERO,
        );
        let blade = WindBladeShot::new(
            &shot_object,
            ShotConfig {
                damage: 9,
                speed: 5.0,
                range: 18.0,
            },
        );
        let mut damages = Vec::new();
        for _ in 0..3 {
            let target = detached(
                &context,
                Master::RightPlayer,
                PrefabType::FireSlime,
                Vector3::RIGHT,
            );
            let damageable = RecordingDamageable::new(&target);
            target.add_component_immediately(damageable.clone());
            blade.on_collision_with_enemy(&target);
            blade.on_collision_with_enemy(&target);
            damages.push(
                damageable
                    .hits
                    .borrow()
                    .iter()
                    .map(|hit| hit.0.damage)
                    .collect::<Vec<_>>(),
            );
        }
        assert_eq!(damages, vec![vec![9], vec![6], vec![4]]);
    }
}
