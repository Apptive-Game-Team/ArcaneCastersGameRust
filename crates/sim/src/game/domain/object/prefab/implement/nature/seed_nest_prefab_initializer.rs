//! Port of `J/game/domain/object/prefab/implement/nature/SeedNestPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::magic::spawner::Spawner;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct SeedNestPrefabInitializer;

impl PrefabInitializer for SeedNestPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::SeedNest
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let seed_nest_parameters = context.get_parameters().object(GameObjectKey::SeedNest);

        game_object.add_collider(CircleCollider::new(
            game_object,
            seed_nest_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(Spawner::with_options(
            game_object,
            seed_nest_parameters.int_value(ParameterKey::Hp),
            PrefabType::SeedSpirit,
            seed_nest_parameters.float_value(ParameterKey::AttackInterval),
            true,
            1,
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            seed_nest_parameters.float_value(ParameterKey::Duration),
        ));
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
