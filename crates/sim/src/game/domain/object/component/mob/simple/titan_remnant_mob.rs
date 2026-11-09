//! Port of `J/game/domain/object/component/mob/simple/TitanRemnantMob.java`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::Detector;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::util::combat_range;

pub struct TitanRemnantMob {
    parent: TimedBehaviorMob,
    attack_range: f32,
    detector: RefCell<Option<Rc<dyn Detector>>>,
}

impl TitanRemnantMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent =
                TimedBehaviorMob::build(game_object, this, max_hp, 0.0, attack_interval, None);
            parent.ready_attack();
            let weak = this.clone();
            parent.set_behavior(Some(Rc::new(move || {
                weak.upgrade().is_some_and(|mob| mob.attack())
            })));
            Self {
                parent,
                attack_range,
                detector: RefCell::new(None),
            }
        })
    }

    fn attack(&self) -> bool {
        let game_object = self.game_object();
        // Java: detector is null until start() and throws a NullPointerException.
        let detector = self
            .detector
            .borrow()
            .clone()
            .expect("titan remnant attacked before start");
        let Some(target) = detector.detect_with(&game_object, &|candidate| {
            combat_range::contains(&game_object, candidate, self.attack_range as f64)
        }) else {
            return false;
        };

        GameObject::new(
            game_object.get_master(),
            PrefabType::TitanFist,
            target.get_position().grounded(),
            &self.game_context(),
        );
        game_object.set_status(Status::Attack);
        true
    }
}

impl Component for TitanRemnantMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        *self.detector.borrow_mut() = Some(Rc::new(ClosestEnemyDetector::new(
            &self.game_context(),
            TargetMask::Any.bit(),
        )));
        game_object.draw_circle(
            Vector3::ZERO,
            combat_range::reach_from(&game_object, self.attack_range),
            GizmoCategory::AttackRange,
        );
    }

    fn update(&self) {
        self.parent.update();
    }

    component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        IntervalAttacker
    );
}

impl Mob for TitanRemnantMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(TitanRemnantMob);
crate::impl_mob_traits!(TitanRemnantMob);
crate::impl_timed_behavior_mob_traits!(TitanRemnantMob, parent);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    fn object(
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
        context: &GameContext,
    ) -> GameObjectRef {
        let object = GameObject::new_detached(master, prefab_type, position, context);
        object.add_collider(CircleCollider::new(&object, 0.5, false));
        object.set_status(Status::Idle);
        object
    }

    #[test]
    fn creates_fist_at_server_selected_enemy_position() {
        let context = GameContext::for_test();
        context.set_delta_time(1.0);
        let remnant = object(
            Master::LeftPlayer,
            PrefabType::TitanRemnant,
            Vector3::ZERO,
            &context,
        );
        let enemy = object(
            Master::RightPlayer,
            PrefabType::Player,
            Vector3::new(2.0, 0.0, 1.0),
            &context,
        );
        enemy.add_component_immediately(DummyMob::new(&enemy, 20));
        let session_data = context.get_game_session_data();
        session_data.push_game_object(remnant.clone());
        session_data.push_game_object(enemy.clone());

        let mob = TitanRemnantMob::new(&remnant, 40, 1.0, 4.0);
        mob.start();
        mob.update();

        let created = session_data.game_objects_to_add_snapshot();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::TitanFist);
        assert_eq!(created[0].get_master(), Master::LeftPlayer);
        assert_eq!(created[0].get_position(), Vector3::new(2.0, 0.0, 1.0));
        assert_eq!(remnant.get_status(), Status::Attack);
    }
}
