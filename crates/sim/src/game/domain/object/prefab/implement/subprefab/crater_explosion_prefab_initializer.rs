//! Port of `J/game/domain/object/prefab/implement/subprefab/CraterExplosionPrefabInitializer.java`.

use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct CraterExplosionPrefabInitializer;

impl PrefabInitializer for CraterExplosionPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::CraterExplosion
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        // Damage belongs to CraterShell exactly once; this body is presentation only.
        let radius = context
            .get_parameters()
            .object(GameObjectKey::CraterShell)
            .float_value(ParameterKey::Radius);
        game_object.draw_circle(Vector3::ZERO, radius, GizmoCategory::AreaOfEffect);
        game_object.add_component(TimedSelfDestroyer::new(game_object, 0.6));
    }
}
