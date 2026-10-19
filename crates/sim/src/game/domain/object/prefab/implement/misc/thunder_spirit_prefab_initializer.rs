//! Port of `J/game/domain/object/prefab/implement/misc/ThunderSpiritPrefabInitializer.java`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::projectile_range_attack_mob::ProjectileRangeAttackMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct ThunderSpiritPrefabInitializer;

impl PrefabInitializer for ThunderSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ThunderSpirit
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::ThunderSpirit);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object
            .add_component_immediately(ZPhysics::with_hover(game_object, AERIAL_MOB_INIT_HEIGHT));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(ProjectileRangeAttackMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            "ElectricShot",
            0.5,
        ));
        game_object.set_elements([ElementType::Lightning, ElementType::Wind]);
        game_object.add_component(ElectricDeathEnergy::new(game_object));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
