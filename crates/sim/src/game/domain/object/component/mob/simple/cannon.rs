//! Port of `J/game/domain/object/component/mob/simple/Cannon.java`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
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
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::{Effect, Status};
use crate::game::util::combat_range;

const DEFAULT_ATTACK_DURATION: f32 = 0.5;

pub struct Cannon {
    parent: TimedBehaviorMob,
    attack_info: AttackInfo,
    target_mask: i32,
    detector: RefCell<Option<Rc<dyn Detector>>>,
    attack_duration: f32,
    attack_range: f32,
    large_target_streak: Cell<Option<(i32, i32)>>,
}

impl Cannon {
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
                weak.upgrade().is_some_and(|cannon| cannon.attack())
            })));
            Self {
                parent,
                attack_info: AttackInfo::new(damage, ElementType::Rock).with_attacker(game_object),
                target_mask,
                detector: RefCell::new(None),
                attack_duration,
                attack_range,
                large_target_streak: Cell::new(None),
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
            .expect("cannon attacked before start");
        let Some(target) = detector.detect_with(&game_object, &|candidate| {
            combat_range::contains(&game_object, candidate, self.attack_range as f64)
        }) else {
            self.large_target_streak.set(None);
            return false;
        };

        if !target.has_component::<dyn Damageable>() {
            return false;
        }

        if TargetCategory::is_large_unit(&target) {
            let id = target.get_id();
            let hits = match self.large_target_streak.get() {
                Some((previous, hits)) if previous == id => (hits + 1).min(3),
                _ => 1,
            };
            self.large_target_streak.set(Some((id, hits)));
        } else {
            self.large_target_streak.set(None);
        }

        let mut hit = self.attack_info.clone();
        if let Some((_, hits)) = self.large_target_streak.get() {
            hit.damage = hit.damage.saturating_mul(2 + hits) / 2;
        }

        projection::create_projection(
            &self.game_context(),
            &game_object,
            &target,
            "RockShot",
            self.attack_duration,
        );
        target.add_component_immediately(Rc::new(CannonImpact {
            base: ComponentBase::new(&target),
            origin: game_object.get_position(),
            hit,
            remaining: Cell::new(self.attack_duration),
        }));
        game_object.set_status(Status::Attack);
        true
    }
}

struct CannonImpact {
    base: ComponentBase,
    origin: Vector3,
    hit: AttackInfo,
    remaining: Cell<f32>,
}

impl Component for CannonImpact {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let remaining = self.remaining.get() - self.game_context().get_delta_time();
        self.remaining.set(remaining);
        if remaining > 0.0 {
            return;
        }

        let target = self.game_object();
        target.remove_component(self);
        if target.is_destroyed() || target.is_dying() {
            return;
        }
        if let Some(damageable) = target.get_component::<dyn Damageable>() {
            damageable.on_damaged(self.hit.clone());
        }
        if !target.is_destroyed()
            && !target.is_dying()
            && TargetCategory::of(&target) == TargetCategory::Unit
            && let Some(receiver) = target.get_component::<dyn EffectReceiver>()
        {
            let direction = target
                .get_position()
                .subtract(self.origin)
                .grounded()
                .normalize();
            receiver.on_receive_directional(Effect::Knockback, direction, 1.0);
        }
    }
}

impl Component for Cannon {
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

impl Mob for Cannon {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

impl FrenzyImmune for Cannon {}
impl MindControlImmune for Cannon {}

crate::impl_mob_damageable!(Cannon);
crate::impl_mob_traits!(Cannon);
crate::impl_timed_behavior_mob_traits!(Cannon, parent);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::effect::statuseffect::knockback_status_effect::KnockbackStatusEffect;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::mob::simple::summon_mob::SummonMob;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    #[test]
    fn consecutive_hits_ramp_against_large_units_and_knock_back_on_impact() {
        let context = GameContext::for_test();
        let tower = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::GroundCannon,
            Vector3::new(4.0, 0.0, 5.0),
            &context,
        );
        let cannon = Cannon::new(&tower, 400, 100, TargetMask::Ground.bit(), 3.0, 6.0);
        cannon.start();

        let target = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::WallGolem,
            Vector3::new(7.0, 0.0, 5.0),
            &context,
        );
        let mob = SummonMob::new(&target, 1000, 1.0, 1.0, 1.0, PrefabType::Vine, 90);
        target.add_component_immediately(mob.clone());
        target.add_component_immediately(CommonEffectReceiver::new(&target));
        target.set_status(Status::Idle);
        context
            .get_game_session_data()
            .push_game_object(target.clone());

        for expected_hp in [850, 650, 400] {
            assert!(cannon.attack());
            let impact = target
                .get_component::<CannonImpact>()
                .expect("cannonball in flight");
            let before_impact = Mob::get_hp(mob.as_ref());
            context.set_delta_time(0.25);
            impact.update();
            assert_eq!(Mob::get_hp(mob.as_ref()), before_impact);
            impact.update();
            assert_eq!(Mob::get_hp(mob.as_ref()), expected_hp);
            assert!(
                !target
                    .get_components_to_add_of::<KnockbackStatusEffect>()
                    .is_empty()
            );
            target.flush_components();
            let knockback = target
                .get_component::<KnockbackStatusEffect>()
                .expect("impact applied knockback");
            target.remove_component(knockback.as_ref());
            target.flush_components();
        }
    }
}
