//! The magic beans by name: what Spring's `ApplicationContext` gives `DatabaseMagicParser`
//! (`containsBean(name)`, `getBean(name, Magic.class)`). Built once per process, like
//! [`PrefabProvider`](crate::game::domain::object::prefab::prefab_provider::PrefabProvider).

use std::collections::HashMap;
use std::sync::Arc;

use super::implement;
use super::magic::Magic;

#[derive(Default)]
pub struct MagicRegistry {
    beans: HashMap<&'static str, Arc<dyn Magic>>,
}

impl std::fmt::Debug for MagicRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&&str> = self.beans.keys().collect();
        names.sort();
        f.debug_struct("MagicRegistry")
            .field("beans", &names)
            .finish()
    }
}

impl MagicRegistry {
    /// A registry with no magic at all.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every magic ported so far. Each `implement` family registers itself from its own module
    /// (`implement::register_all`), so adding a family touches one line there.
    pub fn standard() -> Self {
        let mut registry = Self::new();
        implement::register_all(&mut registry);
        registry
    }

    /// `@Component("<bean name>")`. A later registration under the same name replaces the earlier.
    pub fn register(&mut self, bean_name: &'static str, magic: Arc<dyn Magic>) {
        self.beans.insert(bean_name, magic);
    }

    /// `applicationContext.containsBean(name)`.
    pub fn contains_bean(&self, bean_name: &str) -> bool {
        self.beans.contains_key(bean_name)
    }

    /// `applicationContext.getBean(name, Magic.class)`.
    pub fn get_bean(&self, bean_name: &str) -> Option<Arc<dyn Magic>> {
        self.beans.get(bean_name).cloned()
    }

    pub fn bean_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.beans.keys().copied()
    }
}
