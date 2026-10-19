//! Port of `J/game/domain/object/Element.java`.

use std::collections::{BTreeMap, BTreeSet};

use crate::game::domain::magic::element_type::ElementType;
use crate::game::util::source_key::SourceKey;

#[derive(Debug, Clone, Default)]
pub struct Element {
    native_set: BTreeSet<ElementType>,
    // EnumMap<ElementType, identity set of sources>; a source appears at most once per element
    bonus_sources: BTreeMap<ElementType, Vec<SourceKey>>,
}

impl Element {
    pub fn new() -> Self {
        Self::default()
    }

    /// The native and bonus elements in enum order, or `{NONE}` when there are none.
    pub fn total(&self) -> BTreeSet<ElementType> {
        let mut out = self.native_set.clone();
        for (element, sources) in &self.bonus_sources {
            if !sources.is_empty() {
                out.insert(*element);
            }
        }
        if out.is_empty() {
            out.insert(ElementType::None);
        }
        out
    }

    pub fn has(&self, element: ElementType) -> bool {
        if self.native_set.contains(&element) {
            return true;
        }
        self.bonus_sources
            .get(&element)
            .is_some_and(|sources| !sources.is_empty())
    }

    pub fn native_has(&self, element: ElementType) -> bool {
        self.native_set.contains(&element)
    }

    pub fn add_native(&mut self, element: ElementType) {
        self.native_set.insert(element);
    }

    pub fn remove_native(&mut self, element: ElementType) {
        self.native_set.remove(&element);
    }

    pub fn add_bonus(&mut self, element: ElementType, source: SourceKey) {
        let sources = self.bonus_sources.entry(element).or_default();
        if !sources.contains(&source) {
            sources.push(source);
        }
    }

    pub fn remove_bonus(&mut self, element: ElementType, source: SourceKey) {
        let Some(sources) = self.bonus_sources.get_mut(&element) else {
            return;
        };
        sources.retain(|candidate| *candidate != source);
        if sources.is_empty() {
            self.bonus_sources.remove(&element);
        }
    }

    pub fn clear_bonus_from(&mut self, source: SourceKey) {
        for sources in self.bonus_sources.values_mut() {
            sources.retain(|candidate| *candidate != source);
        }
        self.bonus_sources.retain(|_, sources| !sources.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_is_none_when_empty_and_merges_bonus_sources() {
        let mut element = Element::new();
        assert_eq!(element.total(), BTreeSet::from([ElementType::None]));

        element.add_native(ElementType::Water);
        element.add_bonus(ElementType::Fire, SourceKey::from_raw(1));
        element.add_bonus(ElementType::Fire, SourceKey::from_raw(2));
        assert_eq!(
            element.total(),
            BTreeSet::from([ElementType::Fire, ElementType::Water])
        );

        element.remove_bonus(ElementType::Fire, SourceKey::from_raw(1));
        assert!(element.has(ElementType::Fire));
        element.clear_bonus_from(SourceKey::from_raw(2));
        assert!(!element.has(ElementType::Fire));
        assert!(element.native_has(ElementType::Water));
    }
}
