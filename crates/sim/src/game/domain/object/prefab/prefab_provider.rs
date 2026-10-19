//! Port of `J/game/domain/object/prefab/PrefabProvider.java`.
//!
//! Java looks the initializer up as the Spring bean named by `PrefabType::get_bean_name`. The
//! port keeps a registry from bean name to initializer. It is built once per process and shared
//! by every session (`Arc<PrefabProvider>` in the context).

use std::collections::HashMap;
use std::sync::Arc;

use super::implement;
use super::prefab_initializer::PrefabInitializer;
use super::prefab_type::PrefabType;
use crate::game::domain::object::game_object::GameObjectRef;

#[derive(Default)]
pub struct PrefabProvider {
    initializers: HashMap<&'static str, Arc<dyn PrefabInitializer>>,
}

impl std::fmt::Debug for PrefabProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&&str> = self.initializers.keys().collect();
        names.sort();
        f.debug_struct("PrefabProvider")
            .field("initializers", &names)
            .finish()
    }
}

impl PrefabProvider {
    /// A registry with no initializer at all.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every initializer ported so far. Each `implement` family registers itself from its own
    /// module (`implement::register_all`), so adding a family touches one line there.
    pub fn standard() -> Self {
        let mut provider = Self::new();
        implement::register_all(&mut provider);
        provider
    }

    /// `@Component("<bean name>")`. A later registration under the same name replaces the earlier.
    pub fn register(&mut self, bean_name: &'static str, initializer: Arc<dyn PrefabInitializer>) {
        self.initializers.insert(bean_name, initializer);
    }

    /// `PrefabProvider.get(prefabType)`.
    pub fn get(&self, prefab_type: PrefabType) -> Option<Arc<dyn PrefabInitializer>> {
        self.initializers.get(prefab_type.get_bean_name()).cloned()
    }

    pub fn contains(&self, prefab_type: PrefabType) -> bool {
        self.initializers.contains_key(prefab_type.get_bean_name())
    }

    /// `PrefabProvider.get(type).initialize(object)`. Panics when no initializer is registered,
    /// as Spring throws `NoSuchBeanDefinitionException`; object creation catches it and drops the
    /// object.
    pub fn initialize(&self, game_object: &GameObjectRef) {
        let prefab_type = game_object.get_type();
        match self.get(prefab_type) {
            Some(initializer) => initializer.initialize(game_object),
            None => panic!(
                "No prefab initializer registered for {prefab_type:?} (bean '{}')",
                prefab_type.get_bean_name()
            ),
        }
    }
}
