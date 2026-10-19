//! Port of `J/game/domain/object/component/effect/receiver/CommonEffectReceiver.java`.
//!
//! `BuildingEffectReceiver` and `LightningSummonEffectReceiver` extend this class in Java. Here
//! each embeds a `CommonEffectReceiver` (never added to the object) and calls its methods the way
//! the Java subclasses call `super`. Everything the shared code needs from the object (the base,
//! `add_component`) is identity-free, so the embedded copy behaves like the Java superclass part.
//! Look a receiver up as "a common receiver" with `get_component::<dyn CommonEffectReceiving>()`.

use std::rc::Rc;

use super::effect_receiver::EffectReceiver;
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{
    Component, ComponentBase, downcast_component,
};
use crate::game::domain::object::component::effect::effect_apply_policy::EffectApplyPolicy;
use crate::game::domain::object::component::effect::effect_immune_chart;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::bubble_status_effect::BubbleStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::burn_status_effect::BurnStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::dot_status_effect::DotStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::frenzy_status_effect::FrenzyStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::inspired_status_effect::InspiredStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::knockback_status_effect::KnockbackStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::shock_status_effect::ShockStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::snared_status_effect::SnaredStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::wet_status_effect::WetStatusEffect;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::Effect;

/// A receiver that is, or extends, `CommonEffectReceiver`.
pub trait CommonEffectReceiving: EffectReceiver {
    fn common(&self) -> &CommonEffectReceiver;
}

pub struct CommonEffectReceiver {
    base: ComponentBase,
}

impl CommonEffectReceiver {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self::build(game_object))
    }

    /// The value itself, for a receiver that embeds it.
    pub(crate) fn build(game_object: &GameObject) -> Self {
        Self {
            base: ComponentBase::new(game_object),
        }
    }

    /// `getEffectByKey`: the active effects first, then the ones queued this frame.
    pub fn get_effect_by_key(&self, key: StatusEffectKey) -> Option<Rc<dyn BaseStatusEffect>> {
        let game_object = self.game_object();
        game_object
            .get_all_components()
            .iter()
            .chain(game_object.get_components_to_add().iter())
            .filter_map(downcast_component::<dyn BaseStatusEffect>)
            .find(|effect| key == effect.get_key())
    }

    /// `applyEffect`: refresh or extend the effect already under `key`, or create one with
    /// `factory`. `duration` is what a re-application sets.
    pub fn apply_effect<T: BaseStatusEffect + 'static>(
        &self,
        key: StatusEffectKey,
        factory: impl FnOnce() -> Rc<T>,
        policy: EffectApplyPolicy,
        duration: f32,
    ) {
        if let Some(existing) = self.get_effect_by_key(key) {
            match policy {
                EffectApplyPolicy::Ignore => {}
                EffectApplyPolicy::RefreshDuration => existing.refresh(duration),
                // 2단 상태이상 구현 x
                EffectApplyPolicy::ExtendDuration => existing.extend(duration),
            }
            return;
        }
        let created = factory();
        self.game_object().add_component(created);
    }

    /// `statusParameters().floatValue(key)`
    pub(crate) fn status_float(&self, key: ParameterKey) -> f32 {
        self.game_context()
            .get_parameters()
            .object(GameObjectKey::Game)
            .float_value(key)
    }

    /// `statusParameters().intValue(key)`
    pub(crate) fn status_int(&self, key: ParameterKey) -> i32 {
        self.game_context()
            .get_parameters()
            .object(GameObjectKey::Game)
            .int_value(key)
    }

    /// `onReceive(Effect)` of this class.
    pub fn receive(&self, effect: Effect) {
        let game_object = self.game_object();
        if effect_immune_chart::is_immune_to(&game_object, effect) {
            return;
        }
        match effect {
            Effect::Wet => {
                let duration = self.status_float(ParameterKey::WetDuration);
                self.apply_effect(
                    StatusEffectKey::WetReceive,
                    || WetStatusEffect::new(&game_object, duration, StatusEffectKey::WetReceive),
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
                if game_object.get_element().has(ElementType::Nature) {
                    let heal = self.status_int(ParameterKey::WetNatureHeal);
                    self.apply_effect(
                        StatusEffectKey::DotHealNatureWithWaterField,
                        || {
                            DotStatusEffect::new(
                                &game_object,
                                duration,
                                -heal,
                                ElementType::None,
                                StatusEffectKey::DotHealNatureWithWaterField,
                            )
                        },
                        EffectApplyPolicy::RefreshDuration,
                        duration,
                    );
                }
            }
            Effect::Burn => {
                let duration = self.status_float(ParameterKey::BurnDuration);
                let damage = self.status_int(ParameterKey::BurnTotalDamage);
                self.apply_effect(
                    StatusEffectKey::BurnReceive,
                    || BurnStatusEffect::new(&game_object, duration, StatusEffectKey::BurnReceive),
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
                self.apply_effect(
                    StatusEffectKey::DotDealBurn,
                    || {
                        DotStatusEffect::new(
                            &game_object,
                            duration,
                            damage,
                            ElementType::Fire,
                            StatusEffectKey::DotDealBurn,
                        )
                    },
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::Shock => {
                let duration = self.status_float(ParameterKey::ShockStunDuration);
                self.apply_effect(
                    StatusEffectKey::ShockReceive,
                    || {
                        ShockStatusEffect::new(
                            &game_object,
                            duration,
                            StatusEffectKey::ShockReceive,
                        )
                    },
                    EffectApplyPolicy::RefreshDuration,
                    self.status_float(ParameterKey::ShockRefreshDuration),
                );
            }
            Effect::Snared => {
                let duration = self.status_float(ParameterKey::SnareDuration);
                self.apply_effect(
                    StatusEffectKey::SnaredReceive,
                    || {
                        SnaredStatusEffect::new(
                            &game_object,
                            duration,
                            self.status_int(ParameterKey::SnareFireDamage),
                            self.status_float(ParameterKey::SnareSlowPercent),
                            StatusEffectKey::SnaredReceive,
                        )
                    },
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::LeafFieldHeal => {
                let duration = self.status_float(ParameterKey::LeafFieldHealDuration);
                let heal = self.status_int(ParameterKey::LeafFieldHealAmount);
                self.apply_effect(
                    StatusEffectKey::DotHealNatureField,
                    || {
                        DotStatusEffect::new(
                            &game_object,
                            duration,
                            -heal,
                            ElementType::None,
                            StatusEffectKey::DotHealNatureField,
                        )
                    },
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::Sandstorm => {
                let duration = self.status_float(ParameterKey::SandstormEffectDuration);
                let damage = self.status_int(ParameterKey::SandstormEffectDamage);
                self.apply_effect(
                    StatusEffectKey::DotSandStorm,
                    || {
                        DotStatusEffect::new(
                            &game_object,
                            duration,
                            damage,
                            ElementType::None,
                            StatusEffectKey::DotSandStorm,
                        )
                    },
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::Frenzy => self.apply_effect(
                StatusEffectKey::FrenzyReceive,
                || FrenzyStatusEffect::new(&game_object, 10.0, StatusEffectKey::FrenzyReceive),
                EffectApplyPolicy::RefreshDuration,
                10.0,
            ),
            Effect::Bubble => self.apply_effect(
                StatusEffectKey::BubbleReceive,
                || BubbleStatusEffect::new(&game_object, 8.0, StatusEffectKey::BubbleReceive),
                EffectApplyPolicy::RefreshDuration,
                8.0,
            ),
            Effect::Inspired => self.apply_effect(
                StatusEffectKey::InspiredReceive,
                || InspiredStatusEffect::new(&game_object, 10.0, StatusEffectKey::InspiredReceive),
                EffectApplyPolicy::RefreshDuration,
                10.0,
            ),
            _ => {}
        }
    }

    /// `onReceive(Effect, float)` of this class. `outer` is the receiver the call arrived on, so
    /// the fallback `onReceive(effect)` reaches a subclass's override as it does in Java.
    pub fn receive_duration(&self, outer: &dyn EffectReceiver, effect: Effect, duration: f32) {
        let game_object = self.game_object();
        if effect == Effect::Frenzy {
            self.apply_effect(
                StatusEffectKey::FrenzyReceive,
                || FrenzyStatusEffect::new(&game_object, duration, StatusEffectKey::FrenzyReceive),
                EffectApplyPolicy::RefreshDuration,
                duration,
            );
            return;
        }
        if effect != Effect::Inspired {
            outer.on_receive(effect);
            return;
        }
        self.apply_effect(
            StatusEffectKey::InspiredReceive,
            || InspiredStatusEffect::new(&game_object, duration, StatusEffectKey::InspiredReceive),
            EffectApplyPolicy::RefreshDuration,
            duration,
        );
    }

    /// `onReceive(Effect, Vector3, float)` of this class.
    pub fn receive_directional(&self, direction: Vector3, prox: f32) {
        let game_object = self.game_object();
        self.apply_effect(
            StatusEffectKey::KnockbackReceive,
            || {
                KnockbackStatusEffect::new(
                    &game_object,
                    direction,
                    prox,
                    StatusEffectKey::KnockbackReceive,
                )
            },
            EffectApplyPolicy::Ignore,
            3.0,
        );
    }
}

impl Collidable for CommonEffectReceiver {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl EffectReceiver for CommonEffectReceiver {
    fn on_receive(&self, effect: Effect) {
        self.receive(effect);
    }

    fn on_receive_duration(&self, effect: Effect, duration: f32) {
        self.receive_duration(self, effect, duration);
    }

    fn on_receive_directional(&self, _effect: Effect, direction: Vector3, prox: f32) {
        self.receive_directional(direction, prox);
    }
}

impl CommonEffectReceiving for CommonEffectReceiver {
    fn common(&self) -> &CommonEffectReceiver {
        self
    }
}

impl Component for CommonEffectReceiver {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(EffectReceiver, Collidable, CommonEffectReceiving);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::building_effect_receiver::BuildingEffectReceiver;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/effect/receiver/StatusEffectParameterTest.java
    fn tuned_context() -> Rc<GameContext> {
        let rows = [
            ("burn_duration", 7.0),
            ("burn_total_damage", 9.0),
            ("wet_duration", 6.0),
            ("wet_nature_heal", 4.0),
            ("shock_stun_duration", 2.0),
            ("shock_refresh_duration", 5.0),
            ("snare_duration", 8.0),
            ("snare_fire_damage", 11.0),
            ("snare_slow_percent", 0.25),
            ("leaf_field_heal_duration", 12.0),
            ("leaf_field_heal_amount", 6.0),
            ("sandstorm_effect_duration", 1.5),
            ("sandstorm_effect_damage", 4.0),
            ("building_snare_heal", 3.0),
        ];
        let rows: Vec<(&str, &str, f64)> = rows
            .iter()
            .map(|(name, value)| ("game", *name, *value))
            .collect();
        context_with_parameters(&rows)
    }

    fn owner(context: &GameContext, element: ElementType) -> GameObjectRef {
        let owner = detached(
            context,
            Master::LeftPlayer,
            PrefabType::SeedSpirit,
            Vector3::ZERO,
        );
        owner.set_element(element);
        owner
    }

    fn remaining(receiver: &CommonEffectReceiver, key: StatusEffectKey) -> f32 {
        receiver
            .get_effect_by_key(key)
            .unwrap_or_else(|| panic!("{key:?} is missing"))
            .get_remaining()
    }

    #[test]
    fn ordinary_effects_read_tuned_values() {
        let context = tuned_context();
        let owner = owner(&context, ElementType::Nature);
        let receiver = CommonEffectReceiver::new(&owner);

        receiver.on_receive(Effect::Burn);
        assert_eq!(remaining(&receiver, StatusEffectKey::BurnReceive), 7.0);
        assert_eq!(remaining(&receiver, StatusEffectKey::DotDealBurn), 7.0);

        receiver.on_receive(Effect::Wet);
        assert_eq!(remaining(&receiver, StatusEffectKey::WetReceive), 6.0);
        assert_eq!(
            remaining(&receiver, StatusEffectKey::DotHealNatureWithWaterField),
            6.0
        );

        receiver.on_receive(Effect::LeafFieldHeal);
        assert_eq!(
            remaining(&receiver, StatusEffectKey::DotHealNatureField),
            12.0
        );

        receiver.on_receive(Effect::Sandstorm);
        assert_eq!(remaining(&receiver, StatusEffectKey::DotSandStorm), 1.5);
    }

    #[test]
    fn control_effects_read_tuned_values() {
        let context = tuned_context();
        let owner = owner(&context, ElementType::None);
        let receiver = CommonEffectReceiver::new(&owner);

        receiver.on_receive(Effect::Shock);
        assert_eq!(remaining(&receiver, StatusEffectKey::ShockReceive), 2.0);

        receiver.on_receive(Effect::Snared);
        assert_eq!(remaining(&receiver, StatusEffectKey::SnaredReceive), 8.0);
    }

    #[test]
    fn building_snare_heal_reads_tuned_value() {
        let context = tuned_context();
        let owner = owner(&context, ElementType::None);
        let receiver = BuildingEffectReceiver::new(&owner);
        receiver.on_receive(Effect::Snared);
        assert_eq!(
            remaining(receiver.common(), StatusEffectKey::SnaredReceive),
            8.0
        );
    }

    #[test]
    fn reapplying_refreshes_the_duration_and_knockback_is_ignored_while_active() {
        let context = tuned_context();
        let owner = owner(&context, ElementType::None);
        let receiver = CommonEffectReceiver::new(&owner);
        receiver.on_receive(Effect::Burn);
        receiver
            .get_effect_by_key(StatusEffectKey::BurnReceive)
            .unwrap()
            .extend(3.0);
        receiver.on_receive(Effect::Burn);
        assert_eq!(remaining(&receiver, StatusEffectKey::BurnReceive), 7.0);

        receiver.on_receive_directional(Effect::Knockback, Vector3::RIGHT, 1.0);
        let first = receiver
            .get_effect_by_key(StatusEffectKey::KnockbackReceive)
            .unwrap();
        receiver.on_receive_directional(Effect::Knockback, Vector3::LEFT, 1.0);
        let second = receiver
            .get_effect_by_key(StatusEffectKey::KnockbackReceive)
            .unwrap();
        assert!(Rc::ptr_eq(&first, &second));
    }

    #[test]
    fn immune_elements_block_the_matching_effect() {
        let context = tuned_context();
        let owner = owner(&context, ElementType::Fire);
        let receiver = CommonEffectReceiver::new(&owner);
        receiver.on_receive(Effect::Burn);
        assert!(
            receiver
                .get_effect_by_key(StatusEffectKey::BurnReceive)
                .is_none()
        );
        receiver.on_receive(Effect::Wet);
        assert!(
            receiver
                .get_effect_by_key(StatusEffectKey::WetReceive)
                .is_some()
        );
    }

    #[test]
    fn a_frenzy_with_a_duration_uses_that_duration() {
        let context = tuned_context();
        let owner = owner(&context, ElementType::None);
        let receiver = CommonEffectReceiver::new(&owner);
        receiver.on_receive_duration(Effect::Frenzy, 4.0);
        assert_eq!(remaining(&receiver, StatusEffectKey::FrenzyReceive), 4.0);
    }
}
