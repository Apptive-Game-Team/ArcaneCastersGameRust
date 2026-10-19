//! Port of `J/game/domain/object/component/effect/RockDeathRemnant.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::rock_remnant_size::RockRemnantSize;
use crate::component_interfaces;
use crate::game::domain::object::component::combat_death_listener::CombatDeathListener;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;

pub struct RockDeathRemnant {
    base: ComponentBase,
    size: RockRemnantSize,
    consumed: Cell<bool>,
}

impl RockDeathRemnant {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Self::with_size(game_object, RockRemnantSize::Small)
    }

    pub fn with_size(game_object: &GameObject, size: RockRemnantSize) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            size,
            consumed: Cell::new(false),
        })
    }
}

impl CombatDeathListener for RockDeathRemnant {
    fn on_combat_death(&self) {
        if self.consumed.get() {
            return;
        }
        self.consumed.set(true);
        let game_object = self.game_object();
        GameObject::new(
            game_object.get_master(),
            self.size.remnant_prefab(),
            game_object.get_position(),
            &self.game_context(),
        );
    }
}

impl Component for RockDeathRemnant {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(CombatDeathListener);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::test_support::{
        RecordingObserver, TestMob, context,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    // J/.../component/effect/RockDeathRemnantTest.java
    fn observed_context() -> (Rc<GameContext>, Rc<RecordingObserver>) {
        let context = context();
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));
        (context, observer)
    }

    #[test]
    fn lethal_combat_damage_creates_one_owned_rock_remnant_at_the_death_position() {
        let (context, observer) = observed_context();
        let death_position = Vector3::new(3.0, 2.0, 4.0);
        let dead_rock = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::RockGolem,
            death_position,
            &context,
        );
        dead_rock.set_status(Status::Idle);
        dead_rock.set_element(ElementType::Rock);
        dead_rock.add_component(RockDeathRemnant::new(&dead_rock));
        dead_rock.flush_components();
        let mob = TestMob::new(&dead_rock, 10, 1.0);

        mob.apply_damage(AttackInfo::new(10, ElementType::None));

        let created = observer.created.borrow();
        assert_eq!(created.len(), 1);
        let remnant = &created[0];
        assert_eq!(remnant.get_type(), PrefabType::RockRemnant);
        assert_eq!(remnant.get_master(), Master::LeftPlayer);
        assert_eq!(remnant.get_position(), death_position);
    }

    #[test]
    fn repeated_combat_death_callback_creates_only_one_rock_remnant() {
        let (context, observer) = observed_context();
        let dead_rock = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
            &context,
        );
        let remnant = RockDeathRemnant::new(&dead_rock);
        remnant.on_combat_death();
        remnant.on_combat_death();
        assert_eq!(observer.created.borrow().len(), 1);
    }

    #[test]
    fn medium_source_creates_medium_rock_remnant() {
        let (context, observer) = observed_context();
        let dead_rock = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::RockGolem,
            Vector3::ZERO,
            &context,
        );
        RockDeathRemnant::with_size(&dead_rock, RockRemnantSize::Medium).on_combat_death();
        assert_eq!(
            observer.created.borrow()[0].get_type(),
            PrefabType::MediumRockRemnant
        );
    }

    #[test]
    fn direct_destroy_does_not_create_rock_remnant() {
        let (context, observer) = observed_context();
        let dead_rock = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::RockGolem,
            Vector3::ZERO,
            &context,
        );
        dead_rock.add_component(RockDeathRemnant::new(&dead_rock));
        dead_rock.flush_components();
        dead_rock.destroy();
        assert!(observer.created.borrow().is_empty());
    }

    #[test]
    fn out_of_bounds_destroy_does_not_create_rock_remnant() {
        let (context, observer) = observed_context();
        let dead_rock = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::RockGolem,
            Vector3::ZERO,
            &context,
        );
        dead_rock.add_component(RockDeathRemnant::new(&dead_rock));
        dead_rock.flush_components();
        dead_rock.set_position(Vector3::new(10_000.0, 0.0, 10_000.0));
        assert!(observer.created.borrow().is_empty());
        assert_eq!(dead_rock.get_status(), Status::Destroyed);
    }

    #[test]
    fn rock_remnant_size_maps_prefabs_both_ways() {
        assert_eq!(
            RockRemnantSize::from_prefab(PrefabType::MediumRockRemnant),
            Some(RockRemnantSize::Medium)
        );
        assert_eq!(RockRemnantSize::from_prefab(PrefabType::RockGolem), None);
        assert_eq!(
            RockRemnantSize::Small.summoned_prefab(),
            PrefabType::MiniRock
        );
        assert_eq!(RockRemnantSize::Small.blast_remainder_prefab(), None);
        assert_eq!(
            RockRemnantSize::Medium.blast_remainder_prefab(),
            Some(PrefabType::RockRemnant)
        );
    }
}
