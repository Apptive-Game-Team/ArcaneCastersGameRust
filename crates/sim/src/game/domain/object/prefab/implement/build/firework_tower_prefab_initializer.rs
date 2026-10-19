//! Port of `J/game/domain/object/prefab/implement/build/FireworkTowerPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::building_effect_receiver::BuildingEffectReceiver;
use crate::game::domain::object::component::magic::firework_launcher::FireworkLauncher;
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
pub struct FireworkTowerPrefabInitializer;

impl PrefabInitializer for FireworkTowerPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireworkTower
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::FireworkTower);
        // firework_tower.attack_range is not read here: it exists only so the client indicator
        // can draw the blast radius before it happens. The real explosion radius comes from
        // firework_shell.radius, and the database migration is what keeps the two equal. If they
        // ever drift apart the indicator will show a blast area that does not match the real
        // explosion.
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(DummyMob::new(game_object, p.int_value(ParameterKey::Hp)));
        game_object.add_component(FireworkLauncher::new(
            game_object,
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackOffset),
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
        game_object.add_component_immediately(BuildingEffectReceiver::new(game_object));
        game_object.set_element(ElementType::Fire);
    }
}
