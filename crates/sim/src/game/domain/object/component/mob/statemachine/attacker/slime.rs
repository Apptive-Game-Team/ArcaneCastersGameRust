//! Port of `J/game/domain/object/component/mob/statemachine/attacker/Slime.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::game_object::GameObject;

pub struct Slime {
    parent: MeleeAttackMob,
}

impl Slime {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
            )
        })
    }

    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
    ) -> Self {
        Self {
            parent: MeleeAttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
            ),
        }
    }
}

impl AsBehaviorMob for Slime {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

crate::impl_behavior_mob_component!(Slime);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::test_support::{RecordingObserver, context};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    fn slime_object(context: &GameContext, element_type: ElementType) -> GameObjectRef {
        let slime_object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::ElectricSlime,
            Vector3::ZERO,
            context,
        );
        slime_object.set_element(element_type);
        slime_object
    }

    #[test]
    fn lightning_death_creates_one_electric_field() {
        let context = context();
        let slime_object = slime_object(&context, ElementType::Lightning);
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));

        Slime::new(&slime_object, 1, 1.0, 0, 0, 1.0)
            .apply_damage(AttackInfo::new(1, ElementType::None));

        let created = observer.created.borrow();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::ElectricField);
        assert!(slime_object.is_destroyed());
    }

    #[test]
    fn elemental_death_field_belongs_to_the_slime_owner() {
        let context = context();
        let slime_object = slime_object(&context, ElementType::Fire);
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));

        Slime::new(&slime_object, 1, 1.0, 0, 0, 1.0)
            .apply_damage(AttackInfo::new(1, ElementType::None));

        let created = observer.created.borrow();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::FireField);
        assert_eq!(created[0].get_master(), Master::LeftPlayer);
        assert!(slime_object.is_destroyed());
    }

    #[test]
    fn direct_on_death_leaves_no_field() {
        let context = context();
        let slime_object = slime_object(&context, ElementType::Fire);
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));

        Slime::new(&slime_object, 1, 1.0, 0, 0, 1.0).on_death();

        assert!(observer.created.borrow().is_empty());
    }
}
