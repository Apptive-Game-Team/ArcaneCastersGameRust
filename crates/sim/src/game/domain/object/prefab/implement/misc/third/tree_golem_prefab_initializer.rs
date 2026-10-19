//! Port of `J/game/domain/object/prefab/implement/misc/third/TreeGolemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::component::self_healer::SelfHealer;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::component::path_spawner::PathSpawner;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct TreeGolemPrefabInitializer;

impl PrefabInitializer for TreeGolemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::TreeGolem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::TreeGolem);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(MeleeAttackMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
        ));
        game_object.add_component(SelfHealer::new(
            game_object,
            p.int_value(ParameterKey::HealAmount),
            p.float_value(ParameterKey::HealInterval),
            ElementType::Nature,
        ));
        game_object.add_component(PathSpawner::new(game_object, PrefabType::LeafField, 1.0));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
