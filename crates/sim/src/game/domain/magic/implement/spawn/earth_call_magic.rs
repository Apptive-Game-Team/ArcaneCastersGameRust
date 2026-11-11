//! Port of `J/game/domain/magic/implement/spawn/EarthCallMagic.java`, bean `earth_call`.
//!
//! Not an `ObjectSummoningMagic`: it turns remnants that are already paid for into summons and
//! may produce either `MiniRock` or `RockGolem`, which the single-prefab contract cannot express.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::effect::rock_remnant_size::RockRemnantSize;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Clone, Copy, Default)]
pub struct EarthCallMagic;

impl Magic for EarthCallMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        GameObject::new(master, PrefabType::EarthCall, position, game_context);
        let radius = game_context
            .get_parameters()
            .object(GameObjectKey::EarthCall)
            .float_value(ParameterKey::Radius);
        let remnants: Vec<_> = game_context
            .overlap_sphere_all(position, radius)
            .into_iter()
            .filter(|object| object.is_active())
            .filter(|object| RockRemnantSize::from_prefab(object.get_type()).is_some())
            .collect();

        for remnant in remnants {
            let size = RockRemnantSize::from_prefab(remnant.get_type())
                .expect("filtered to remnant prefabs above");
            let summon_position = remnant.get_position();
            projection::create_projection_from_object(
                game_context,
                &remnant,
                summon_position,
                "RockRemnantConsumed",
                0.0,
            );
            remnant.destroy();
            GameObject::new(
                master,
                size.summoned_prefab(),
                summon_position,
                game_context,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::object::component::test_support::{FixedPhysics, detached};
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::dto::Status;

    fn active(
        context: &GameContext,
        prefab_type: PrefabType,
        master: Master,
        position: Vector3,
    ) -> crate::game::domain::object::game_object::GameObjectRef {
        let object = detached(context, master, prefab_type, position);
        object.set_status(Status::Idle);
        object
    }

    #[test]
    fn converts_small_and_medium_remnants_into_matching_owned_summons() {
        let source = MapParameterSource::new().with("earth_call", "radius", 3.0);
        let context = crate::game::service::game_context::GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::new()),
        );
        let physics = std::rc::Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());

        let small = active(
            &context,
            PrefabType::RockRemnant,
            Master::RightPlayer,
            Vector3::new(2.0, 0.0, 3.0),
        );
        let medium = active(
            &context,
            PrefabType::MediumRockRemnant,
            Master::LeftPlayer,
            Vector3::new(4.0, 0.0, 5.0),
        );
        let unrelated = active(
            &context,
            PrefabType::RockSlime,
            Master::RightPlayer,
            Vector3::new(3.0, 0.0, 4.0),
        );
        *physics.objects.borrow_mut() = vec![small.clone(), medium.clone(), unrelated.clone()];

        EarthCallMagic.run(&context, Master::LeftPlayer, Vector3::new(3.0, 0.0, 4.0));

        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        let types: Vec<_> = created.iter().map(|object| object.get_type()).collect();
        assert_eq!(
            types,
            vec![
                PrefabType::EarthCall,
                PrefabType::MiniRock,
                PrefabType::RockGolem
            ]
        );
        assert!(
            created[1..]
                .iter()
                .all(|object| object.get_master() == Master::LeftPlayer)
        );
        assert_eq!(created[1].get_position(), Vector3::new(2.0, 0.0, 3.0));
        assert_eq!(created[2].get_position(), Vector3::new(4.0, 0.0, 5.0));
        assert!(small.is_destroyed());
        assert!(medium.is_destroyed());
        assert!(!unrelated.is_destroyed());
    }
}
