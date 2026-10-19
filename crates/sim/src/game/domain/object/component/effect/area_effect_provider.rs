//! Port of `J/game/domain/object/component/effect/AreaEffectProvider.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::effect_application::EffectApplication;
use super::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;
use crate::game::util::interval_timer::IntervalTimer;

pub struct AreaEffectProvider {
    base: ComponentBase,
    interval: f32,
    radius: f32,
    effect: Effect,
    counter: Cell<f32>,
}

impl AreaEffectProvider {
    pub fn new(game_object: &GameObject, interval: f32, radius: f32, effect: Effect) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            interval,
            radius,
            effect,
            counter: Cell::new(0.0),
        })
    }
}

impl Component for AreaEffectProvider {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::AreaOfEffect);
    }

    fn update(&self) {
        let context = self.game_context();
        let delta_time = context.get_delta_time();
        self.counter.set(self.counter.get() + delta_time);
        if self.counter.get() < self.interval {
            return;
        }
        self.counter.set(IntervalTimer::carry_over(
            self.counter.get(),
            self.interval,
            delta_time,
        ));

        let game_object = self.game_object();
        for target in context.overlap_sphere_all_of(&game_object, self.radius) {
            if let Some(receiver) = target.get_component::<dyn EffectReceiver>() {
                receiver.on_receive_application(&EffectApplication::new(
                    self.effect,
                    Some(game_object.clone()),
                ));
            }
        }
    }
}
