//! Port of `J/game/domain/object/component/mob/simple/Turret.java`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlImmune;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::Detector;
use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob_status_hooks::{FrenzyImmune, SpeedHolder};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::util::combat_range;

const DEFAULT_ATTACK_DURATION: f32 = 0.5;

pub struct Turret {
    parent: TimedBehaviorMob,
    attack_info: AttackInfo,
    target_mask: i32,
    detector: RefCell<Option<Rc<dyn Detector>>>,
    attack_duration: f32,
    attack_range: f32,
}

impl Turret {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        damage: i32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Self::new_with_duration(
            game_object,
            max_hp,
            damage,
            target_mask,
            DEFAULT_ATTACK_DURATION,
            attack_interval,
            attack_range,
        )
    }

    pub fn new_with_duration(
        game_object: &GameObject,
        max_hp: i32,
        damage: i32,
        target_mask: i32,
        attack_duration: f32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent =
                TimedBehaviorMob::build(game_object, this, max_hp, 0.0, attack_interval, None);
            parent.ready_attack();
            let weak = this.clone();
            parent.set_behavior(Some(Rc::new(move || {
                weak.upgrade().is_some_and(|turret| turret.behave())
            })));
            Self {
                parent,
                attack_info: AttackInfo::new(damage, ElementType::Rock).with_attacker(game_object),
                target_mask,
                detector: RefCell::new(None),
                attack_duration,
                attack_range,
            }
        })
    }

    /// The `Behavior` lambda.
    fn behave(&self) -> bool {
        let game_object = self.game_object();
        let is_rock_turret = game_object.get_type() == PrefabType::RockTurret;
        if is_rock_turret && game_object.get_position().y > 0.0 {
            return false;
        }

        // Java: detector is null until start() and throws a NullPointerException.
        let detector = self
            .detector
            .borrow()
            .clone()
            .expect("turret attacked before start");
        let Some(target) = detector.detect_with(&game_object, &|candidate| {
            (!is_rock_turret || TargetCategory::of(candidate) != TargetCategory::Player)
                && combat_range::contains(&game_object, candidate, self.attack_range as f64)
        }) else {
            return false;
        };

        let Some(damageable) = target.get_component::<dyn Damageable>() else {
            return false;
        };

        damageable.on_damaged_with_delay(self.attack_info.clone(), self.attack_duration);

        projection::create_projection(
            &self.game_context(),
            &game_object,
            &target,
            "RockShot",
            self.attack_duration,
        );

        game_object.set_status(Status::Attack);
        true
    }
}

impl Component for Turret {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        *self.detector.borrow_mut() = Some(Rc::new(ClosestEnemyDetector::new(
            &self.game_context(),
            self.target_mask,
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
        IntervalAttacker,
        FrenzyImmune,
        MindControlImmune,
    );
}

impl Mob for Turret {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

impl FrenzyImmune for Turret {}
impl MindControlImmune for Turret {}

crate::impl_mob_damageable!(Turret);
crate::impl_mob_traits!(Turret);
crate::impl_timed_behavior_mob_traits!(Turret, parent);
