//! Port of `J/game/domain/object/component/effect/AllyOverchargeProvider.java`.

use std::rc::Rc;

use super::effect_application::EffectApplication;
use super::receiver::lightning_summon_effect_receiver::LightningSummonEffectReceiver;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

/// Overcharges the caster's own lightning summons on contact.
///
/// Friendly collisions never reach `on_collision_with_enemy`, so this reaction rides the
/// all-collision hook instead. The shock is delivered through [`LightningSummonEffectReceiver`],
/// which is what turns it into an overcharge, so only lightning summons react and the overcharge
/// duration stays defined in one place.
pub struct AllyOverchargeProvider {
    base: ComponentBase,
}

impl AllyOverchargeProvider {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
        })
    }
}

impl Collidable for AllyOverchargeProvider {
    fn on_collision(&self, other_object: &GameObjectRef) {
        if !EffectApplication::is_friendly(Some(&self.game_object()), other_object) {
            return;
        }
        LightningSummonEffectReceiver::overcharge(other_object);
    }

    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl Component for AllyOverchargeProvider {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiving;
    use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
    use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
    use crate::game::domain::object::component::effect::statuseffect::overcharge_status_effect::OverchargeStatusEffect;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/effect/AllyOverchargeProviderTest.java
    fn electric_shot(context: &GameContext, master: Master) -> GameObjectRef {
        let game_object = detached(context, master, PrefabType::ElectricShot, Vector3::ZERO);
        game_object.set_element(ElementType::Lightning);
        game_object
    }

    fn lightning_summon(context: &GameContext, master: Master) -> GameObjectRef {
        let game_object = detached(context, master, PrefabType::ElectricSlime, Vector3::ZERO);
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(LightningSummonEffectReceiver::new(&game_object));
        game_object.flush_components();
        game_object
    }

    fn rock_summon(context: &GameContext, master: Master) -> GameObjectRef {
        let game_object = detached(context, master, PrefabType::RockSlime, Vector3::ZERO);
        game_object.set_element(ElementType::Rock);
        game_object.add_component(CommonEffectReceiver::new(&game_object));
        game_object.flush_components();
        game_object
    }

    fn overcharge_of(game_object: &GameObject) -> Option<Rc<dyn BaseStatusEffect>> {
        game_object
            .get_component::<LightningSummonEffectReceiver>()
            .unwrap()
            .common()
            .get_effect_by_key(StatusEffectKey::OverchargeReceive)
    }

    #[test]
    fn own_lightning_summon_is_overcharged_on_contact() {
        let context = context();
        let shot = electric_shot(&context, Master::LeftPlayer);
        let summon = lightning_summon(&context, Master::LeftPlayer);
        AllyOverchargeProvider::new(&shot).on_collision(&summon);
        let overcharge = overcharge_of(&summon).expect("overcharged");
        assert_eq!(overcharge.get_key(), StatusEffectKey::OverchargeReceive);
        assert_eq!(
            summon
                .get_components_to_add_of::<OverchargeStatusEffect>()
                .len(),
            1
        );
    }

    #[test]
    fn enemy_lightning_summon_is_not_overcharged() {
        let context = context();
        let shot = electric_shot(&context, Master::LeftPlayer);
        let summon = lightning_summon(&context, Master::RightPlayer);
        AllyOverchargeProvider::new(&shot).on_collision(&summon);
        assert!(overcharge_of(&summon).is_none());
    }

    #[test]
    fn own_non_lightning_summon_takes_nothing() {
        let context = context();
        let shot = electric_shot(&context, Master::LeftPlayer);
        let summon = rock_summon(&context, Master::LeftPlayer);
        AllyOverchargeProvider::new(&shot).on_collision(&summon);
        assert!(summon.get_components::<dyn BaseStatusEffect>().is_empty());
        assert!(summon.get_components_to_add().is_empty());
    }

    #[test]
    fn enemy_collision_callback_does_nothing() {
        let context = context();
        let shot = electric_shot(&context, Master::LeftPlayer);
        let summon = lightning_summon(&context, Master::LeftPlayer);
        AllyOverchargeProvider::new(&shot).on_collision_with_enemy(&summon);
        assert!(overcharge_of(&summon).is_none());
    }
}
