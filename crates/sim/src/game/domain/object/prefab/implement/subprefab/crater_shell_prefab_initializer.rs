//! Port of `J/game/domain/object/prefab/implement/subprefab/CraterShellPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::crater_shell::CraterShell;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct CraterShellPrefabInitializer;

impl PrefabInitializer for CraterShellPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::CraterShell
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let stats = context.get_parameters().object(GameObjectKey::CraterShell);
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component(CraterShell::new(
            game_object,
            stats.float_value(ParameterKey::Speed),
            stats.float_value(ParameterKey::Radius),
        ));
    }
}
