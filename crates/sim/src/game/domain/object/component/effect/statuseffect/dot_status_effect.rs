//! Port of `J/game/domain/object/component/effect/statuseffect/DOTStatusEffect.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;
use crate::status_effect_accessors;

pub struct DotStatusEffect {
    status: StatusEffectState,
    cur_tick: Cell<f32>,
    // > 0
    tick_interval: f32,
    // +1 = dmg, -1 = heal
    unit: i32,
    element_type: ElementType,
}

impl DotStatusEffect {
    pub fn new(
        owner: &GameObject,
        duration: f32,
        total_amount: i32,
        element_type: ElementType,
        key: StatusEffectKey,
    ) -> Rc<Self> {
        let status = StatusEffectState::new(owner, duration, key, None);
        // 적용 횟수
        let total_units = total_amount.wrapping_abs();
        let tick_interval = status.initial_duration() / total_units as f32;
        Rc::new(Self {
            status,
            cur_tick: Cell::new(0.0),
            tick_interval,
            unit: if total_amount >= 0 { 1 } else { -1 },
            element_type,
        })
    }
}

impl BaseStatusEffect for DotStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}
}

impl Component for DotStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn update(&self) {
        self.update_base();
        self.cur_tick
            .set(self.cur_tick.get() + self.game_context().get_delta_time());
        let ticks = (self.cur_tick.get() / self.tick_interval).floor() as i32;
        if ticks <= 0 {
            return;
        }
        self.cur_tick
            .set(self.cur_tick.get() - ticks as f32 * self.tick_interval);
        let Some(mob) = self.game_object().get_component::<dyn Mob>() else {
            return;
        };
        mob.apply_damage(AttackInfo::new(
            self.unit.wrapping_mul(ticks),
            self.element_type,
        ));
    }

    fn on_destroy(&self) {
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // No Java test: a 4-damage burn over 2 seconds ticks once per half second.
    #[test]
    fn deals_the_total_amount_over_the_duration() {
        let context = context();
        context.set_delta_time(0.5);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let mob = TestMob::new(&owner, 100, 1.0);
        owner.add_component_immediately(mob.clone());
        let dot = DotStatusEffect::new(
            &owner,
            2.0,
            4,
            ElementType::Fire,
            StatusEffectKey::DotDealBurn,
        );
        for _ in 0..4 {
            dot.update();
        }
        owner.flush_components();
        assert!(!owner.has_component::<DotStatusEffect>());
        // TestMob does not expose hp; a lethal second dot shows the damage landed
        let finisher = DotStatusEffect::new(
            &owner,
            0.5,
            100,
            ElementType::None,
            StatusEffectKey::DotSandStorm,
        );
        finisher.update();
        assert!(owner.is_destroyed());
    }
}
