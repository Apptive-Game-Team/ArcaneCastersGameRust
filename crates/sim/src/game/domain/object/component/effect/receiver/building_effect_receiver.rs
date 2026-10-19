//! Port of `J/game/domain/object/component/effect/receiver/BuildingEffectReceiver.java`.

use std::rc::Rc;

use super::common_effect_receiver::{CommonEffectReceiver, CommonEffectReceiving};
use super::effect_receiver::EffectReceiver;
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::effect_apply_policy::EffectApplyPolicy;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::effect::statuseffect::burn_status_effect::BurnStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::dot_status_effect::DotStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::inspired_status_effect::InspiredStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::wet_status_effect::WetStatusEffect;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::Effect;

pub struct BuildingEffectReceiver {
    common: CommonEffectReceiver,
}

impl BuildingEffectReceiver {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            common: CommonEffectReceiver::build(game_object),
        })
    }
}

impl Collidable for BuildingEffectReceiver {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl EffectReceiver for BuildingEffectReceiver {
    fn on_receive(&self, effect: Effect) {
        let game_object = self.game_object();
        match effect {
            Effect::Wet => {
                let duration = self.common.status_float(ParameterKey::WetDuration);
                self.common.apply_effect(
                    StatusEffectKey::WetReceive,
                    || WetStatusEffect::new(&game_object, duration, StatusEffectKey::WetReceive),
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::Burn => {
                let duration = self.common.status_float(ParameterKey::BurnDuration);
                self.common.apply_effect(
                    StatusEffectKey::BurnReceive,
                    || BurnStatusEffect::new(&game_object, duration, StatusEffectKey::BurnReceive),
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::Snared => {
                let duration = self.common.status_float(ParameterKey::SnareDuration);
                let heal = self.common.status_int(ParameterKey::BuildingSnareHeal);
                self.common.apply_effect(
                    StatusEffectKey::SnaredReceive,
                    || {
                        DotStatusEffect::new(
                            &game_object,
                            duration,
                            -heal,
                            ElementType::None,
                            StatusEffectKey::SnaredReceive,
                        )
                    },
                    EffectApplyPolicy::RefreshDuration,
                    duration,
                );
            }
            Effect::Inspired => self.common.apply_effect(
                StatusEffectKey::InspiredReceive,
                || InspiredStatusEffect::new(&game_object, 10.0, StatusEffectKey::InspiredReceive),
                EffectApplyPolicy::RefreshDuration,
                10.0,
            ),
            _ => {}
        }
    }

    fn on_receive_duration(&self, effect: Effect, duration: f32) {
        if effect != Effect::Inspired {
            self.on_receive(effect);
            return;
        }
        let game_object = self.game_object();
        self.common.apply_effect(
            StatusEffectKey::InspiredReceive,
            || InspiredStatusEffect::new(&game_object, duration, StatusEffectKey::InspiredReceive),
            EffectApplyPolicy::RefreshDuration,
            duration,
        );
    }

    fn on_receive_directional(&self, _effect: Effect, direction: Vector3, prox: f32) {
        self.common.receive_directional(direction, prox);
    }
}

impl CommonEffectReceiving for BuildingEffectReceiver {
    fn common(&self) -> &CommonEffectReceiver {
        &self.common
    }
}

impl Component for BuildingEffectReceiver {
    fn base(&self) -> &ComponentBase {
        self.common.base()
    }

    component_interfaces!(EffectReceiver, Collidable, CommonEffectReceiving);
}
