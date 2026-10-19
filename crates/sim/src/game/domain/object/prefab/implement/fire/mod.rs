// Ported from J/game/domain/object/prefab/implement/fire.
pub mod dragon_flame_prefab_initializer;
pub mod ember_spirit_prefab_initializer;
pub mod fire_field_prefab_initializer;
pub mod fire_shot_prefab_initializer;
pub mod fire_slime_prefab_initializer;
pub mod fire_summon_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "fire_slime_prefab",
        Arc::new(fire_slime_prefab_initializer::FireSlimePrefabInitializer::default()),
    );
    provider.register(
        "ember_spirit_prefab",
        Arc::new(ember_spirit_prefab_initializer::ember_spirit_prefab_initializer()),
    );
    provider.register(
        "fire_shot_prefab",
        Arc::new(fire_shot_prefab_initializer::FireShotPrefabInitializer),
    );
    provider.register(
        "fire_summon_prefab",
        Arc::new(fire_summon_prefab_initializer::FireSummonPrefabInitializer),
    );
    provider.register(
        "dragon_flame_prefab",
        Arc::new(dragon_flame_prefab_initializer::DragonFlamePrefabInitializer),
    );
    provider.register(
        "fire_field_prefab",
        Arc::new(fire_field_prefab_initializer::FireFieldPrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;

    #[test]
    fn registers_every_fire_prefab_under_its_java_bean_name() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);

        for prefab_type in [
            PrefabType::FireSlime,
            PrefabType::FireShot,
            PrefabType::FireSummon,
            PrefabType::DragonFlame,
            PrefabType::FireField,
        ] {
            assert!(provider.contains(prefab_type), "{prefab_type:?}");
        }
    }

    // PrefabType::EmberSpirit resolves to fire_slime_prefab, so ember_spirit_prefab is registered
    // but never looked up, as in Java; it builds a fire slime from the ember_spirit rows.
    #[test]
    fn ember_spirit_prefab_is_a_fire_slime_built_from_the_ember_spirit_rows() {
        let initializer = super::ember_spirit_prefab_initializer::ember_spirit_prefab_initializer();

        assert_eq!(initializer.prefab_type(), PrefabType::FireSlime);
    }
}

/// What the prefab initializer tests of the fire, lightning and rock families share.
#[cfg(test)]
pub(crate) mod test_support {
    use std::rc::Rc;
    use std::sync::Arc;

    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    const DEFAULT_JAVA_REFERENCE: &str =
        "/home/yunseong/dev/arcane-casters/.worktrees/game/java-reference";

    /// The Java test fixtures (`src/test/resources/sql/component_*.sql`) loaded into a source, or
    /// `None` when the Java checkout is absent (CI has none). `AC_JAVA_REFERENCE` overrides the
    /// default checkout path.
    pub(crate) fn load_fixtures(source: &mut MapParameterSource) -> bool {
        let root =
            std::env::var("AC_JAVA_REFERENCE").unwrap_or_else(|_| DEFAULT_JAVA_REFERENCE.into());
        let dir = std::path::PathBuf::from(root).join("src/test/resources/sql");
        if !dir.is_dir() {
            eprintln!("Java reference checkout not found; skipping");
            return false;
        }
        for name in [
            "component_parameters.sql",
            "component_prefab_parameters.sql",
        ] {
            let sql = std::fs::read_to_string(dir.join(name)).expect("fixture is readable");
            source.load_fixture_sql(&sql).expect("fixture parses");
        }
        true
    }

    /// A context that holds `source` as its parameters and starts prefabs bare, like the mocked
    /// `GameContext` of the Java tests.
    pub(crate) fn context_with(source: MapParameterSource) -> Rc<GameContext> {
        GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::new()),
        )
    }

    pub(crate) fn detached(
        context: &GameContext,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> GameObjectRef {
        crate::game::domain::object::game_object::GameObject::new_detached(
            Master::LeftPlayer,
            prefab_type,
            position,
            context,
        )
    }

    /// `Stream.concat(getComponents(), getComponentsToAdd())` filtered by `instanceof`: whether
    /// the initializer put a `T` on the object, queued or not.
    pub(crate) fn has_any<T: ?Sized + 'static>(game_object: &GameObjectRef) -> bool {
        use crate::game::domain::object::component::component::is_instance;
        game_object
            .get_all_components()
            .iter()
            .chain(game_object.get_components_to_add().iter())
            .any(|component| is_instance::<T>(component.as_ref()))
    }
}
