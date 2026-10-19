//! Port of `J/game/domain/object/prefab/implement/nature/GiantVinePrefabInitializer.java`.

use std::rc::Rc;

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::on_start_seed_spirit_evolver::OnStartSeedSpiritEvolver;
use crate::game::domain::object::component::magic::vine_spawn_context;
use crate::game::domain::object::component::on_start_attacker::{HitTracker, OnStartAttacker};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::Effect;

#[derive(Debug, Default)]
pub struct GiantVinePrefabInitializer;

impl PrefabInitializer for GiantVinePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::GiantVine
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let giant_vine_parameters = context.get_parameters().object(GameObjectKey::GiantVine);
        let radius = giant_vine_parameters.float_value(ParameterKey::Radius);

        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(EffectProvider::new(game_object, Effect::Snared));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            giant_vine_parameters.float_value(ParameterKey::Duration),
        ));
        game_object.add_component(OnStartSeedSpiritEvolver::new(
            game_object,
            radius,
            PrefabType::VineSpirit,
        ));
        let hit_tracker: Option<Rc<dyn HitTracker>> =
            vine_spawn_context::current_tracker().map(|tracker| tracker as Rc<dyn HitTracker>);
        game_object.add_component(OnStartAttacker::with_hit_tracker(
            game_object,
            radius,
            giant_vine_parameters.int_value(ParameterKey::Damage),
            hit_tracker,
        ));
    }
}
