//! Port of `J/game/domain/object/prefab/implement/misc/ManaWellPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::simple::mana_well_mob::ManaWellMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct ManaWellPrefabInitializer;

impl PrefabInitializer for ManaWellPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ManaWell
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::ManaWell);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(ManaWellMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
        ));
        // Java casts the quotient to int before it widens to the float lifetime.
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            ((p.double_value(ParameterKey::Hp) * p.double_value(ParameterKey::AttackInterval)
                / p.double_value(ParameterKey::Damage)) as i32) as f32,
        ));
        game_object.set_elements([ElementType::Lightning, ElementType::Nature]);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
