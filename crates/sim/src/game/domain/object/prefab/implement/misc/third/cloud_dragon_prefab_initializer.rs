//! Port of `J/game/domain/object/prefab/implement/misc/third/CloudDragonPrefabInitializer.java`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::area_effect_provider::AreaEffectProvider;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::cloud_dragon_mob::CloudDragonMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct CloudDragonPrefabInitializer;

impl PrefabInitializer for CloudDragonPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::CloudDragon
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::CloudDragon);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_component(ZPhysics::with_hover(game_object, AERIAL_MOB_INIT_HEIGHT));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(CloudDragonMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            p.float_value(ParameterKey::ChainLightningCooldown),
        ));
        game_object.set_elements([
            ElementType::Water,
            ElementType::Wind,
            ElementType::Lightning,
        ]);
        game_object.add_component(CommonEffectReceiver::new(game_object));
        // Java keeps a commented-out trigger CircleCollider of attack range here.
        game_object.add_component(AreaEffectProvider::new(
            game_object,
            1.0,
            p.float_value(ParameterKey::AttackRange),
            Effect::Wet,
        ));
    }
}
