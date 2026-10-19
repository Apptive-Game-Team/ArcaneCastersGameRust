//! Port of `J/game/domain/object/component/effect/statuseffect/OverchargeStatusEffect.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::Effect;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use crate::game::util::combat_range;
use crate::game::util::source_key::SourceKey;
use crate::status_effect_accessors;

const SPEED_MULTIPLIER: f32 = 1.5;
const PROJECTILE_RANGE: f32 = 2.0;
const PROJECTILE_INTERVAL: f32 = 1.0;
const PROJECTILE_DURATION: f32 = 0.2;
const PROJECTILE_TYPE: &str = "ElectricShot";

pub struct OverchargeStatusEffect {
    status: StatusEffectState,
    speed_bonus_applied: Cell<bool>,
    projectile_timer: Cell<f32>,
}

impl OverchargeStatusEffect {
    pub fn new(owner: &GameObject, duration: f32) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(
                owner,
                duration,
                StatusEffectKey::OverchargeReceive,
                Some(Effect::Overcharge),
            ),
            speed_bonus_applied: Cell::new(false),
            projectile_timer: Cell::new(0.0),
        })
    }

    pub fn apply(owner: &GameObject, duration: f32) {
        if let Some(existing) = owner.get_components::<OverchargeStatusEffect>().first() {
            existing.extend_and_reactivate(duration);
            return;
        }
        if let Some(existing) = owner
            .get_components_to_add_of::<OverchargeStatusEffect>()
            .first()
        {
            existing.extend(duration);
            return;
        }
        owner.add_component(OverchargeStatusEffect::new(owner, duration));
    }

    fn extend_and_reactivate(&self, duration: f32) {
        let game_object = self.game_object();
        let pending_removal = game_object.cancel_component_removal(self);
        if pending_removal {
            self.status
                .set_remaining(f32::max(self.status.get_remaining(), 0.0));
            game_object.add_effect(Effect::Overcharge);
            self.start();
        }
        self.extend(duration);
    }

    fn emit_projectile(&self) {
        let Some(target) = self.find_closest_enemy() else {
            return;
        };
        let context = self.game_context();
        context.add_event(ProjectileDto {
            r#type: PROJECTILE_TYPE.to_string(),
            start: ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: self.game_object().get_id(),
            }),
            end: ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: target.get_id(),
            }),
            duration: PROJECTILE_DURATION,
            width: 0.0,
        });
        let damage = context
            .get_parameters()
            .object(GameObjectKey::ElectricShot)
            .int_value(ParameterKey::Damage);
        let attack_info = AttackInfo::new(damage, ElementType::Lightning);
        for damageable in target.get_components::<dyn Damageable>() {
            damageable.on_damaged_with_delay(attack_info.clone(), PROJECTILE_DURATION);
        }
    }

    fn find_closest_enemy(&self) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        self.game_context()
            .get_active_game_objects()
            .into_iter()
            .filter(|target| target.get_master() != game_object.get_master())
            .filter(|target| !target.get_components::<dyn Damageable>().is_empty())
            .filter(|target| combat_range::contains(&game_object, target, PROJECTILE_RANGE as f64))
            .min_by(|a, b| {
                a.get_position()
                    .distance(game_object.get_position())
                    .total_cmp(&b.get_position().distance(game_object.get_position()))
            })
    }

    fn remove_speed_bonus(&self) {
        if !self.speed_bonus_applied.get() {
            return;
        }
        // every Mob lists SpeedHolder
        let Some(mob) = self.game_object().get_component::<dyn SpeedHolder>() else {
            return;
        };
        mob.get_speed()
            .borrow_mut()
            .remove_multiplier(SourceKey::of(self));
        self.speed_bonus_applied.set(false);
    }
}

impl BaseStatusEffect for OverchargeStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        self.remove_speed_bonus();
        self.expire_base();
    }
}

impl Component for OverchargeStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        let Some(mob) = self.game_object().get_component::<dyn SpeedHolder>() else {
            return;
        };
        if self.speed_bonus_applied.get() {
            return;
        }
        mob.get_speed()
            .borrow_mut()
            .set_multiplier(SourceKey::of(self), SPEED_MULTIPLIER);
        self.speed_bonus_applied.set(true);
    }

    fn update(&self) {
        let active_delta = f32::min(
            self.game_context().get_delta_time(),
            f32::max(self.status.get_remaining(), 0.0),
        );
        self.update_base();
        self.projectile_timer
            .set(self.projectile_timer.get() + active_delta);
        while self.projectile_timer.get() >= PROJECTILE_INTERVAL {
            self.projectile_timer
                .set(self.projectile_timer.get() - PROJECTILE_INTERVAL);
            self.emit_projectile();
        }
    }

    fn on_destroy(&self) {
        self.remove_speed_bonus();
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, TestMob, context, context_with_parameters, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    // J/.../component/effect/statuseffect/OverchargeStatusEffectTest.java
    fn owner_with_mob(context: &GameContext, speed: f32) -> (GameObjectRef, Rc<TestMob>) {
        let owner = detached(
            context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let mob = TestMob::new(&owner, 10, speed);
        owner.add_component_immediately(mob.clone());
        (owner, mob)
    }

    fn speed(mob: &TestMob) -> f32 {
        mob.get_speed().borrow().total()
    }

    #[test]
    fn increases_movement_speed_by_fifty_percent_until_expiration() {
        let context = context();
        context.set_delta_time(1.1);
        let (owner, mob) = owner_with_mob(&context, 10.0);
        let effect = OverchargeStatusEffect::new(&owner, 1.0);
        owner.add_component_immediately(effect.clone());
        assert!(owner.has_effect(Effect::Overcharge));

        effect.start();
        assert_eq!(speed(&mob), 15.0);
        effect.update();
        assert_eq!(speed(&mob), 10.0);
        assert!(!owner.has_effect(Effect::Overcharge));
        owner.flush_components();
        assert!(!owner.has_component::<OverchargeStatusEffect>());
    }

    #[test]
    fn multiplies_already_modified_movement_speed_by_exactly_one_point_five() {
        let context = context();
        context.set_delta_time(1.1);
        let (owner, mob) = owner_with_mob(&context, 10.0);
        mob.get_speed().borrow_mut().add_percent(-0.2);
        let effect = OverchargeStatusEffect::new(&owner, 1.0);

        effect.start();
        assert_eq!(speed(&mob), 12.0);
        effect.update();
        assert_eq!(speed(&mob), 8.0);
    }

    fn shooter_and_target(
        context: &GameContext,
        target_position: Vector3,
    ) -> (GameObjectRef, Rc<RecordingDamageable>) {
        let (owner, _mob) = owner_with_mob(context, 10.0);
        owner.set_status(Status::Idle);
        let target = detached(
            context,
            Master::RightPlayer,
            PrefabType::DragonFlame,
            target_position,
        );
        target.set_status(Status::Idle);
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        context
            .get_game_session_data()
            .push_game_object(owner.clone());
        context.get_game_session_data().push_game_object(target);
        (owner, damageable)
    }

    #[test]
    fn emits_electric_shot_projectile_every_second_and_applies_configured_damage() {
        let context = context_with_parameters(&[("electric_shot", "damage", 4.0)]);
        context.set_delta_time(0.5);
        let (owner, damageable) = shooter_and_target(&context, Vector3::new(2.0, 0.0, 0.0));
        let effect = OverchargeStatusEffect::new(&owner, 2.0);
        effect.start();

        effect.update();
        assert!(context.drain_events::<ProjectileDto>().is_empty());
        assert!(damageable.hits.borrow().is_empty());

        effect.update();
        let events = context.drain_events::<ProjectileDto>();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].r#type, "ElectricShot");
        assert_eq!(events[0].duration, 0.2);
        assert_eq!(
            events[0].start,
            ProjectileTarget::Reference(ReferenceProjectileTarget { id: owner.get_id() })
        );
        assert_eq!(
            damageable.hits.borrow().as_slice(),
            &[(AttackInfo::new(4, ElementType::Lightning), 0.2)]
        );
    }

    #[test]
    fn does_not_emit_electric_shot_beyond_range_two() {
        let context = context_with_parameters(&[("electric_shot", "damage", 4.0)]);
        context.set_delta_time(1.0);
        let (owner, damageable) = shooter_and_target(&context, Vector3::new(2.01, 0.0, 0.0));
        let effect = OverchargeStatusEffect::new(&owner, 2.0);
        effect.start();
        effect.update();
        assert!(context.drain_events::<ProjectileDto>().is_empty());
        assert!(damageable.hits.borrow().is_empty());
    }

    #[test]
    fn reapplication_extends_pending_effect_without_adding_another_component() {
        let context = context();
        let (owner, mob) = owner_with_mob(&context, 10.0);
        let existing = OverchargeStatusEffect::new(&owner, 1.0);
        owner.add_component(existing.clone());
        existing.start();

        OverchargeStatusEffect::apply(&owner, 1.0);
        context.set_delta_time(1.5);
        existing.update();
        assert_eq!(speed(&mob), 15.0);
        assert_eq!(owner.get_components_to_add().len(), 1);
        owner.flush_components();
        assert!(owner.has_component::<OverchargeStatusEffect>());

        context.set_delta_time(0.6);
        existing.update();
        assert_eq!(speed(&mob), 10.0);
        owner.flush_components();
        assert!(!owner.has_component::<OverchargeStatusEffect>());
    }

    #[test]
    fn reapplication_cancels_pending_removal_and_reactivates_the_same_component() {
        let context = context();
        let (owner, mob) = owner_with_mob(&context, 10.0);
        let existing = OverchargeStatusEffect::new(&owner, 1.0);
        owner.add_component_immediately(existing.clone());
        owner.remove_component(&*existing);
        existing.start();
        existing.on_destroy();

        OverchargeStatusEffect::apply(&owner, 1.0);

        assert_eq!(speed(&mob), 15.0);
        assert!(owner.get_components_to_add().is_empty());
        owner.flush_components();
        assert!(owner.has_component::<OverchargeStatusEffect>());
    }
}
