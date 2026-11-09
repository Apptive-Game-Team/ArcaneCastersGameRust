//! Port of `J/game/domain/object/component/mob/statemachine/attacker/WaterSlimeRangeAttackMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::projectile_range_attack_mob::ProjectileRangeAttackMob;
use crate::game::domain::object::game_object::GameObject;

const PROJECTILE_TYPE: &str = "WaterShot";
const PROJECTILE_DURATION: f32 = 0.5;

pub struct WaterSlimeRangeAttackMob {
    parent: ProjectileRangeAttackMob,
}

impl WaterSlimeRangeAttackMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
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
                attack_range,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Self {
        Self {
            parent: ProjectileRangeAttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
                attack_range,
                PROJECTILE_TYPE,
                PROJECTILE_DURATION,
            ),
        }
    }
}

impl AsBehaviorMob for WaterSlimeRangeAttackMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

crate::impl_behavior_mob_component!(WaterSlimeRangeAttackMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::damageable::Damageable;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, RecordingObserver, context, detached,
    };
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
    use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    fn water_slime_at_origin(context: &GameContext) -> GameObjectRef {
        let water_slime = detached(
            context,
            Master::LeftPlayer,
            PrefabType::WaterSlime,
            Vector3::ZERO,
        );
        water_slime.set_element(ElementType::Water);
        water_slime
    }

    fn target_with_damageable(context: &GameContext) -> (GameObjectRef, Rc<RecordingDamageable>) {
        let target = detached(
            context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.0, 0.0, 0.0),
        );
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        (target, damageable)
    }

    fn water_shot(from: &GameObjectRef, to: &GameObjectRef) -> ProjectileDto {
        ProjectileDto {
            r#type: "WaterShot".to_string(),
            start: ProjectileTarget::Reference(ReferenceProjectileTarget { id: from.get_id() }),
            end: ProjectileTarget::Reference(ReferenceProjectileTarget { id: to.get_id() }),
            duration: 0.5,
            width: 0.0,
        }
    }

    #[test]
    fn attack_state_fires_one_water_shot_and_applies_slime_damage_at_its_own_cadence() {
        let context = context();
        let water_slime = water_slime_at_origin(&context);
        let (target, damageable) = target_with_damageable(&context);

        let mob = WaterSlimeRangeAttackMob::new(&water_slime, 10, 1.0, 1, 4, 1.0, 6.0);
        mob.as_behavior_mob().set_target(Some(target.clone()));
        mob.as_behavior_mob().set_attack();

        context.set_delta_time(0.25);
        mob.update();

        assert_eq!(
            context.drain_events::<ProjectileDto>(),
            vec![water_shot(&water_slime, &target)]
        );
        {
            let hits = damageable.hits.borrow();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].0.get_damage(), 4);
            assert!(hits[0].0.get_element().contains(&ElementType::Water));
        }
        assert_eq!(water_slime.get_status(), Status::Attack);

        for _ in 0..3 {
            mob.update();
        }
        assert!(context.drain_events::<ProjectileDto>().is_empty());
        assert_eq!(damageable.hits.borrow().len(), 1);

        mob.update();
        assert_eq!(
            context.drain_events::<ProjectileDto>(),
            vec![water_shot(&water_slime, &target)]
        );
        assert_eq!(damageable.hits.borrow().len(), 2);
    }

    #[test]
    fn separate_water_slimes_fire_independently_without_group_multiplier() {
        let context = context();
        let first = water_slime_at_origin(&context);
        let second = water_slime_at_origin(&context);
        let (target, damageable) = target_with_damageable(&context);
        context.set_delta_time(0.05);

        let first_mob = WaterSlimeRangeAttackMob::new(&first, 10, 1.0, 1, 4, 1.0, 6.0);
        let second_mob = WaterSlimeRangeAttackMob::new(&second, 10, 1.0, 1, 4, 1.0, 6.0);
        for mob in [&first_mob, &second_mob] {
            mob.as_behavior_mob().set_target(Some(target.clone()));
            mob.as_behavior_mob().set_attack();
        }

        first_mob.update();

        assert_eq!(
            context.drain_events::<ProjectileDto>(),
            vec![water_shot(&first, &target)]
        );

        second_mob.update();

        assert_eq!(
            context.drain_events::<ProjectileDto>(),
            vec![water_shot(&second, &target)]
        );
        assert_eq!(damageable.hits.borrow().len(), 2);
        for (hit, _) in damageable.hits.borrow().iter() {
            assert_eq!(hit.get_damage(), 4);
        }
    }

    #[test]
    fn lethal_damage_creates_exactly_one_owned_water_field_at_death_position() {
        let context = context();
        let death_position = Vector3::new(2.0, 0.0, 3.0);
        let water_slime = GameObject::new(
            Master::LeftPlayer,
            PrefabType::WaterSlime,
            death_position,
            &context,
        );
        water_slime.set_element(ElementType::Water);
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));
        let mob = WaterSlimeRangeAttackMob::new(&water_slime, 5, 1.0, 1, 4, 1.0, 6.0);

        mob.on_damaged(AttackInfo::new(5, ElementType::Water));
        mob.on_damaged(AttackInfo::new(5, ElementType::Water));

        let created = observer.created.borrow();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::WaterField);
        assert_eq!(created[0].get_master(), Master::LeftPlayer);
        assert_eq!(created[0].get_position(), death_position);
        assert!(water_slime.is_destroyed());
    }

    #[test]
    fn direct_destroy_does_not_create_death_field() {
        let context = context();
        let water_slime = GameObject::new(
            Master::LeftPlayer,
            PrefabType::WaterSlime,
            Vector3::ZERO,
            &context,
        );
        let mob = WaterSlimeRangeAttackMob::new(&water_slime, 5, 1.0, 1, 4, 1.0, 6.0);
        water_slime.add_component_immediately(mob);
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));

        water_slime.destroy();

        assert!(observer.created.borrow().is_empty());
        assert!(water_slime.is_destroyed());
    }
}
