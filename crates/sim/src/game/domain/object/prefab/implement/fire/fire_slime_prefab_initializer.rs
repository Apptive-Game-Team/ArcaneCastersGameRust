//! Port of `J/game/domain/object/prefab/implement/fire/FireSlimePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
use crate::game::domain::object::component::path_spawner::PathSpawner;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug)]
pub struct FireSlimePrefabInitializer {
    game_object_key: GameObjectKey,
}

impl FireSlimePrefabInitializer {
    /// `ember_spirit_prefab` is this initializer with another key, as Java's subclass overrides
    /// `getGameObjectKey`.
    pub fn new(game_object_key: GameObjectKey) -> Self {
        Self { game_object_key }
    }
}

impl Default for FireSlimePrefabInitializer {
    fn default() -> Self {
        Self::new(GameObjectKey::FireSlime)
    }
}

impl PrefabInitializer for FireSlimePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireSlime
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let slime_parameters = context.get_parameters().object(self.game_object_key);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            slime_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(Slime::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Hp),
            slime_parameters.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            slime_parameters.int_value(ParameterKey::Damage),
            slime_parameters.float_value(ParameterKey::AttackInterval),
        ));
        game_object.add_component_immediately(PathSpawner::new(
            game_object,
            PrefabType::FireField,
            1.0,
        ));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
