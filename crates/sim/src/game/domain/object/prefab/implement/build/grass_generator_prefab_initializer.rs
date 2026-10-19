//! Port of `J/game/domain/object/prefab/implement/build/GrassGeneratorPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::building_effect_receiver::BuildingEffectReceiver;
use crate::game::domain::object::component::magic::grass_spread::GrassSpread;
use crate::game::domain::object::component::magic::seed_spirit_vine_summoner::SeedSpiritVineSummoner;
use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct GrassGeneratorPrefabInitializer;

impl PrefabInitializer for GrassGeneratorPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::GrassGenerator
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::GrassGenerator);
        let radius = p.float_value(ParameterKey::Radius);
        let effect_radius = p.float_value(ParameterKey::EffectRadius);
        let leaf_field_radius = context
            .get_parameters()
            .object(GameObjectKey::LeafField)
            .float_value(ParameterKey::Radius);

        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_collider(CircleCollider::new(game_object, radius, false));
        game_object.add_component(DummyMob::new(game_object, p.int_value(ParameterKey::Hp)));
        game_object.add_component(GrassSpread::new(
            game_object,
            p.float_value(ParameterKey::AttackInterval),
            effect_radius,
            p.int_value(ParameterKey::Quantity),
            leaf_field_radius,
        ));
        game_object.add_component(SeedSpiritVineSummoner::new(game_object, effect_radius));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(BuildingEffectReceiver::new(game_object));
    }
}
