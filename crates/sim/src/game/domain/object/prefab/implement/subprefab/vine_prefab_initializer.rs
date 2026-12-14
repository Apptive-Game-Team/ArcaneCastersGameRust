//! Port of `J/game/domain/object/prefab/implement/subprefab/VinePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use std::rc::Rc;

use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::on_start_seed_spirit_evolver::OnStartSeedSpiritEvolver;
use crate::game::domain::object::component::magic::vine_spawn_context;
use crate::game::domain::object::component::on_start_attacker::{HitTracker, OnStartAttacker};
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct VinePrefabInitializer;

impl PrefabInitializer for VinePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Vine
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::Vine);
        let radius = parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(EffectProvider::new(game_object, Effect::Snared));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            parameters.float_value(ParameterKey::Duration),
        ));
        game_object.add_component(OnStartSeedSpiritEvolver::new(
            game_object,
            radius,
            PrefabType::VineSpirit,
        ));
        let hit_tracker =
            vine_spawn_context::current_tracker().map(|tracker| tracker as Rc<dyn HitTracker>);
        game_object.add_component(OnStartAttacker::with_hit_tracker(
            game_object,
            radius,
            vine_spawn_context::current_damage()
                .unwrap_or_else(|| parameters.int_value(ParameterKey::Damage)),
            hit_tracker,
        ));
    }
}
