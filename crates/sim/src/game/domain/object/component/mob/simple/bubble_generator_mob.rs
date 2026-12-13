//! Port of `J/game/domain/object/component/mob/simple/BubbleGeneratorMob.java`.

use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::effect::statuseffect::bubble_status_effect::BubbleStatusEffect;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::{Effect, Status};
use crate::game::util::combat_range;

const PROJECTILE_TYPE: &str = "WaterShot";

pub struct BubbleGeneratorMob {
    parent: TimedBehaviorMob,
    attack_range: f32,
    projectile_speed: f32,
}

impl BubbleGeneratorMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        attack_interval: f32,
        attack_range: f32,
        projectile_speed: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent =
                TimedBehaviorMob::build(game_object, this, max_hp, 0.0, attack_interval, None);
            let weak = this.clone();
            // setBehavior(this::shootBubble)
            parent.set_behavior(Some(Rc::new(move || {
                weak.upgrade().is_some_and(|mob| mob.shoot_bubble())
            })));
            Self {
                parent,
                attack_range,
                projectile_speed,
            }
        })
    }

    fn shoot_bubble(&self) -> bool {
        let game_object = self.game_object();
        let Some(target) = self.find_target() else {
            return false;
        };

        let projectile_duration = (target.get_position().distance(game_object.get_position())
            / self.projectile_speed as f64) as f32;
        projection::create_projection(
            &self.game_context(),
            &game_object,
            &target,
            PROJECTILE_TYPE,
            projectile_duration,
        );

        target
            .get_component::<CommonEffectReceiver>()
            .expect("bubble target has no effect receiver")
            .on_receive(Effect::Bubble);
        game_object.set_status(Status::Attack);
        true
    }

    fn find_target(&self) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        let mut closest: Option<GameObjectRef> = None;
        let mut closest_distance = f64::MAX;
        for target in self
            .game_context()
            .get_game_session_data()
            .game_objects_snapshot()
        {
            if std::ptr::eq(target.as_ref(), game_object.as_ref())
                || !target.is_active()
                || target.is_dying()
                || !combat_range::contains(&game_object, &target, self.attack_range as f64)
                || target.get_master() != game_object.get_master()
                || !target.has_component::<CommonEffectReceiver>()
                || !target.has_component::<dyn Damageable>()
                || BubbleStatusEffect::is_full(&target)
            {
                continue;
            }
            let distance = target.get_position().distance(game_object.get_position());
            // Stream.min keeps the first of equal elements.
            if closest.is_none() || distance < closest_distance {
                closest_distance = distance;
                closest = Some(target);
            }
        }
        closest
    }
}

impl Component for BubbleGeneratorMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        let game_object = self.game_object();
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

impl Mob for BubbleGeneratorMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(BubbleGeneratorMob);
crate::impl_mob_traits!(BubbleGeneratorMob);
crate::impl_timed_behavior_mob_traits!(BubbleGeneratorMob, parent);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    #[test]
    fn keeps_targeting_the_nearest_ally_until_it_has_three_layers() {
        let context = context();
        let source = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::BubbleGenerator,
            Vector3::ZERO,
        );
        let generator = BubbleGeneratorMob::new(&source, 100, 1.0, 5.0, 3.0);
        let ally = |position| {
            let target = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::FireSlime,
                position,
            );
            target.add_component_immediately(CommonEffectReceiver::new(&target));
            target.add_component_immediately(RecordingDamageable::new(&target));
            target.set_status(Status::Idle);
            context
                .get_game_session_data()
                .push_game_object(target.clone());
            target
        };
        let near = ally(Vector3::RIGHT);
        let far = ally(Vector3::new(2.0, 0.0, 0.0));
        for _ in 0..3 {
            assert!(Rc::ptr_eq(&generator.find_target().unwrap(), &near));
            near.get_component::<CommonEffectReceiver>()
                .unwrap()
                .on_receive(Effect::Bubble);
        }
        assert!(Rc::ptr_eq(&generator.find_target().unwrap(), &far));
    }
}
