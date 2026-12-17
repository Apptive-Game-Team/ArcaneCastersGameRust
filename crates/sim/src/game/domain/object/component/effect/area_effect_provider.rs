//! Port of `J/game/domain/object/component/effect/AreaEffectProvider.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Effect, Master};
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
            if self.effect == Effect::Burn
                && !matches!(
                    (game_object.get_master(), target.get_master()),
                    (Master::LeftPlayer, Master::RightPlayer)
                        | (Master::RightPlayer, Master::LeftPlayer)
                )
            {
                continue;
            }
            if let Some(receiver) = target.get_component::<dyn EffectReceiver>() {
                receiver.on_receive(self.effect);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, context_with_parameters, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    #[test]
    fn burn_aura_only_ignites_opponents() {
        let ctx = context_with_parameters(&[
            ("game", "burn_duration", 3.0),
            ("game", "burn_total_damage", 30.0),
        ]);
        let physics = Rc::new(FixedPhysics::default());
        ctx.set_physics(physics.clone());
        ctx.set_delta_time(1.0);
        let source = detached(
            &ctx,
            Master::LeftPlayer,
            PrefabType::FireSpirit,
            Vector3::ZERO,
        );
        let receivers = [Master::LeftPlayer, Master::None, Master::RightPlayer].map(|master| {
            let unit = detached(&ctx, master, PrefabType::SeedSpirit, Vector3::ZERO);
            let receiver = CommonEffectReceiver::new(&unit);
            unit.add_component_immediately(receiver.clone());
            physics.objects.borrow_mut().push(unit);
            receiver
        });
        AreaEffectProvider::new(&source, 1.0, 1.5, Effect::Burn).update();
        assert_eq!(
            receivers.map(|r| r.get_effect_by_key(StatusEffectKey::BurnReceive).is_some()),
            [false, false, true]
        );
    }
}
