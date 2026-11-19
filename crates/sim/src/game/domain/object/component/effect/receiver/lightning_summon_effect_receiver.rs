//! Port of `J/game/domain/object/component/effect/receiver/LightningSummonEffectReceiver.java`.

use std::rc::Rc;

use super::common_effect_receiver::{CommonEffectReceiver, CommonEffectReceiving};
use super::effect_receiver::EffectReceiver;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::effect_application::EffectApplication;
use crate::game::domain::object::component::effect::statuseffect::overcharge_status_effect::OverchargeStatusEffect;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;

const OVERCHARGE_DURATION: f32 = 3.0;

pub struct LightningSummonEffectReceiver {
    common: CommonEffectReceiver,
}

impl LightningSummonEffectReceiver {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            common: CommonEffectReceiver::build(game_object),
        })
    }

    /// Overcharges `target` when it is a lightning summon, and does nothing otherwise.
    /// Shock is the carrier so the overcharge duration stays defined in one place.
    pub fn overcharge(target: &GameObject) {
        let Some(receiver) = target.get_component::<LightningSummonEffectReceiver>() else {
            return;
        };
        receiver.on_receive(Effect::Shock);
    }
}

impl Collidable for LightningSummonEffectReceiver {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl EffectReceiver for LightningSummonEffectReceiver {
    fn on_receive_application(&self, application: &EffectApplication) {
        if application.effect == Effect::Shock && !application.is_friendly_to(&self.game_object()) {
            self.common.receive(Effect::Shock);
            return;
        }
        self.on_receive(application.effect);
    }

    fn on_receive(&self, effect: Effect) {
        if effect != Effect::Shock {
            self.common.receive(effect);
            return;
        }
        OverchargeStatusEffect::apply(&self.game_object(), OVERCHARGE_DURATION);
    }

    fn on_receive_duration(&self, effect: Effect, duration: f32) {
        self.common.receive_duration(self, effect, duration);
    }

    fn on_receive_directional(&self, _effect: Effect, direction: Vector3, prox: f32) {
        self.common.receive_directional(direction, prox);
    }
}

impl CommonEffectReceiving for LightningSummonEffectReceiver {
    fn common(&self) -> &CommonEffectReceiver {
        &self.common
    }
}

impl Component for LightningSummonEffectReceiver {
    fn base(&self) -> &ComponentBase {
        self.common.base()
    }

    component_interfaces!(EffectReceiver, Collidable, CommonEffectReceiving);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
    use crate::game::domain::object::component::test_support::{
        context, context_with_parameters, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/effect/receiver/LightningSummonEffectReceiverTest.java
    fn lightning_summon(context: &GameContext) -> GameObjectRef {
        let game_object = detached(
            context,
            Master::LeftPlayer,
            PrefabType::ElectricSlime,
            Vector3::ZERO,
        );
        game_object.set_element(ElementType::Lightning);
        game_object
    }

    fn shock_source(context: &GameContext, master: Master) -> GameObjectRef {
        detached(context, master, PrefabType::ElectricShot, Vector3::ZERO)
    }

    #[test]
    fn shock_applies_overcharge_instead_of_stun() {
        let context = context();
        let owner = lightning_summon(&context);
        let receiver = LightningSummonEffectReceiver::new(&owner);
        receiver.on_receive(Effect::Shock);
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::ShockReceive)
                .is_none()
        );
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::OverchargeReceive)
                .is_some()
        );
    }

    #[test]
    fn restacking_shock_extends_overcharge_duration() {
        let context = context();
        let owner = lightning_summon(&context);
        let receiver = LightningSummonEffectReceiver::new(&owner);
        receiver.on_receive(Effect::Shock);
        receiver.on_receive(Effect::Shock);
        let overcharge = receiver
            .common
            .get_effect_by_key(StatusEffectKey::OverchargeReceive)
            .unwrap();
        assert_eq!(overcharge.get_remaining(), 6.0);
    }

    #[test]
    fn enemy_shock_stuns_the_summon_without_overcharging_it() {
        let context = context_with_parameters(&[
            ("game", "shock_stun_duration", 2.0),
            ("game", "shock_refresh_duration", 2.0),
        ]);
        let owner = lightning_summon(&context);
        let receiver = LightningSummonEffectReceiver::new(&owner);
        receiver.on_receive_application(&EffectApplication::new(
            Effect::Shock,
            Some(shock_source(&context, Master::RightPlayer)),
        ));
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::OverchargeReceive)
                .is_none()
        );
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::ShockReceive)
                .is_some()
        );
    }

    #[test]
    fn friendly_shock_overcharges_the_summon() {
        let context = context();
        let owner = lightning_summon(&context);
        let receiver = LightningSummonEffectReceiver::new(&owner);
        receiver.on_receive_application(&EffectApplication::new(
            Effect::Shock,
            Some(shock_source(&context, Master::LeftPlayer)),
        ));
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::OverchargeReceive)
                .is_some()
        );
    }

    #[test]
    fn neutral_field_shock_overcharges_either_side() {
        let context = context();
        let owner = lightning_summon(&context);
        let receiver = LightningSummonEffectReceiver::new(&owner);
        receiver.on_receive_application(&EffectApplication::new(
            Effect::Shock,
            Some(shock_source(&context, Master::None)),
        ));
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::OverchargeReceive)
                .is_some()
        );
    }

    #[test]
    fn common_receiver_applies_shock_to_lightning_units() {
        let context = context_with_parameters(&[
            ("game", "shock_stun_duration", 2.0),
            ("game", "shock_refresh_duration", 2.0),
        ]);
        let owner = lightning_summon(&context);
        let receiver = CommonEffectReceiver::new(&owner);
        receiver.on_receive(Effect::Shock);
        assert!(
            receiver
                .get_effect_by_key(StatusEffectKey::ShockReceive)
                .is_some()
        );
        assert!(
            receiver
                .get_effect_by_key(StatusEffectKey::OverchargeReceive)
                .is_none()
        );
    }

    #[test]
    fn a_duration_call_reaches_the_override_like_a_virtual_call() {
        // CommonEffectReceiver.onReceive(effect, duration) falls back to this.onReceive(effect),
        // which is the summon's override
        let context = context();
        let owner = lightning_summon(&context);
        let receiver = LightningSummonEffectReceiver::new(&owner);
        receiver.on_receive_duration(Effect::Shock, 9.0);
        assert!(
            receiver
                .common
                .get_effect_by_key(StatusEffectKey::OverchargeReceive)
                .is_some()
        );
    }
}
