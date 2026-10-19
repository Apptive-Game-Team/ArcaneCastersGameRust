//! Port of `J/game/domain/object/component/IntervalAttacker.java`.

use std::cell::RefCell;

use crate::game::domain::stat::Stat;

/// A component that attacks on a repeating interval and lets an effect change how fast that
/// interval runs.
///
/// Effects that hasten or slow an attack reach every such component through this trait, so a
/// component starts taking them the moment it implements it (and lists it in
/// `component_interfaces!`). They used to fetch each concrete class by name instead, which meant
/// every new paced component had to be added to each effect by hand, and one that was missed
/// simply never sped up.
pub trait IntervalAttacker {
    /// Java returns the live `Stat`; the implementer keeps it in a `RefCell` so an effect can
    /// call `borrow_mut().set_modifier_percent(..)` on it.
    fn get_attack_interval(&self) -> &RefCell<Stat>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component_interfaces;
    use crate::game::domain::object::component::component::{Component, ComponentBase};
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use std::rc::Rc;

    struct Paced {
        base: ComponentBase,
        attack_interval: RefCell<Stat>,
    }

    impl IntervalAttacker for Paced {
        fn get_attack_interval(&self) -> &RefCell<Stat> {
            &self.attack_interval
        }
    }

    impl Component for Paced {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(IntervalAttacker);
    }

    // Java's IntervalAttackerCoverageTest scans the classpath with reflection for components that
    // declare getAttackInterval() without implementing IntervalAttacker. Rust has no such scan, so
    // the invariant that remains checkable is the lookup itself: a component that lists the trait
    // is found through it, which is what the effects rely on.
    #[test]
    fn a_paced_component_is_found_through_the_interface() {
        let context = context();
        let game_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let paced = Rc::new(Paced {
            base: ComponentBase::new(&game_object),
            attack_interval: RefCell::new(Stat::new(1.0)),
        });
        game_object.add_component_immediately(paced);
        let found = game_object.get_components::<dyn IntervalAttacker>();
        assert_eq!(found.len(), 1);
        found[0]
            .get_attack_interval()
            .borrow_mut()
            .set_modifier_percent(-0.5);
        assert_eq!(found[0].get_attack_interval().borrow().total(), 0.5);
    }
}
