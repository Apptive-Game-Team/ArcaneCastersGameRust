//! Port of `J/game/domain/object/component/mob/simple/BubbleGeneratorMob.java`.

use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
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
            .get_component::<dyn EffectReceiver>()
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
                || !combat_range::contains(&game_object, &target, self.attack_range as f64)
                || target.get_master() != game_object.get_master()
                || !target.has_component::<dyn EffectReceiver>()
                || target.get_components::<dyn Damageable>().is_empty()
                || target
                    .get_components::<dyn BaseStatusEffect>()
                    .iter()
                    .any(|effect| effect.get_key() == StatusEffectKey::BubbleReceive)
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
