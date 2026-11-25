//! Port of `J/game/domain/object/component/mob/statemachine/attacker/SummonerMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::util::combat_range;

pub struct SummonerMob {
    parent: BehaviorMob,
}

impl SummonerMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        prefab_type: PrefabType,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                prefab_type,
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
        attack_interval: f32,
        attack_range: f32,
        prefab_type: PrefabType,
    ) -> Self {
        let summoner = game_object.downgrade();
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            let Some(summoner) = summoner.upgrade() else {
                return false;
            };
            let mut summon_position = target.get_position();
            let offset = summon_position.subtract(summoner.get_position()).grounded();
            // The range that let this attack start was measured from the summoner's own collider
            // edge, so the point it may summon on is that far past the edge, not past the centre.
            // Clamping to the bare range drops the summon inside the summoner's own body and
            // leaves it short of the target by exactly the summoner's radius.
            let max_summon_distance = combat_range::reach_from(&summoner, attack_range);
            if offset.distance(Vector3::ZERO) > max_summon_distance as f64 {
                summon_position = summoner
                    .get_position()
                    .plus(offset.normalize().multiply(max_summon_distance));
            }
            let context = summoner.get_game_context();
            let summoned = GameObject::new(
                summoner.get_master(),
                prefab_type,
                summon_position,
                &context,
            );
            if prefab_type == PrefabType::MagmaFist && !summoned.is_destroyed() {
                context.add_event(GameEventDto::summon_attack(
                    summoner.get_id(),
                    summoned.get_id(),
                ));
            }
            true
        });
        Self {
            parent: BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                Some(behavior),
                false,
            ),
        }
    }
}

impl AsBehaviorMob for SummonerMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(SummonerMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{RecordingObserver, context};
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    const SUMMONER_RADIUS: f32 = 1.5;
    const ATTACK_RANGE: f32 = 1.5;
    const FIST_ATTACK_RANGE: f64 = 1.0;

    /// Hands the summoner a target and puts it straight into the attack state, as the Java tests
    /// do, then runs one frame long enough for the attack interval to pass.
    fn summon_once(
        context: &GameContext,
        summoner_object: &GameObjectRef,
        target: &GameObjectRef,
        target_radius: Option<f32>,
        attack_interval: f32,
        attack_range: f32,
        delta_time: f32,
    ) -> GameObjectRef {
        let observer = Rc::new(RecordingObserver::default());
        context.set_observer(Some(observer.clone()));
        context.set_delta_time(delta_time);
        let summoner_mob = SummonerMob::new(
            summoner_object,
            10,
            1.0,
            1,
            attack_interval,
            attack_range,
            PrefabType::MagmaFist,
        );
        summoner_mob
            .as_behavior_mob()
            .set_target(Some(target.clone()));
        if let Some(target_radius) = target_radius {
            summoner_mob
                .as_behavior_mob()
                .set_target_radius(target_radius);
        }
        summoner_mob.as_behavior_mob().set_attack();

        summoner_mob.update();

        let created = observer.created.borrow();
        assert_eq!(created.len(), 1);
        created[0].clone()
    }

    #[test]
    fn records_the_caster_and_its_fist_independently_of_object_status() {
        let context = context();
        let first = GameObject::new(
            Master::LeftPlayer,
            PrefabType::MagmaSpirit,
            Vector3::new(2.0, 0.0, 3.0),
            &context,
        );
        let second = GameObject::new(
            Master::LeftPlayer,
            PrefabType::MagmaSpirit,
            Vector3::new(2.0, 0.0, 3.2),
            &context,
        );
        let target = GameObject::new(
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(4.0, 0.0, 3.1),
            &context,
        );
        let first_fist = summon_once(&context, &first, &target, None, 1.0, 5.0, 1.1);
        first.set_status(crate::game::dto::Status::Damaged);
        let second_fist = summon_once(&context, &second, &target, None, 1.0, 5.0, 1.1);

        assert_eq!(
            context.drain_events::<GameEventDto>(),
            [
                GameEventDto::summon_attack(first.get_id(), first_fist.get_id()),
                GameEventDto::summon_attack(second.get_id(), second_fist.get_id()),
            ]
        );
        assert_eq!(first.get_status(), crate::game::dto::Status::Damaged);
        assert_eq!(second.get_status(), crate::game::dto::Status::Idle);
    }

    #[test]
    fn summons_owned_prefab_at_target_position_when_target_is_within_range() {
        let context = context();
        let summoner_object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::MagmaSpirit,
            Vector3::new(2.0, 0.0, 3.0),
            &context,
        );
        let target = GameObject::new(
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.2, 0.0, 4.6),
            &context,
        );

        let summoned = summon_once(&context, &summoner_object, &target, None, 1.0, 5.0, 1.1);

        assert_eq!(summoned.get_type(), PrefabType::MagmaFist);
        assert_eq!(summoned.get_master(), Master::LeftPlayer);
        assert_eq!(summoned.get_position(), target.get_position());
    }

    #[test]
    fn summons_owned_prefab_at_maximum_range_when_target_center_is_outside_range() {
        let context = context();
        let summoner_object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::MagmaSpirit,
            Vector3::new(2.0, 0.0, 3.0),
            &context,
        );
        let target = GameObject::new(
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(8.0, 0.0, 11.0),
            &context,
        );
        target.add_collider(CircleCollider::new(&target, 6.0, false));

        let summoned = summon_once(
            &context,
            &summoner_object,
            &target,
            Some(6.0),
            1.0,
            5.0,
            1.1,
        );

        assert_eq!(summoned.get_type(), PrefabType::MagmaFist);
        assert_eq!(summoned.get_master(), Master::LeftPlayer);
        let position = summoned.get_position();
        assert!((position.x - 5.0).abs() < 0.0001);
        assert_eq!(position.y, 0.0);
        assert!((position.z - 7.0).abs() < 0.0001);
        assert!((position.distance(summoner_object.get_position()) - 5.0).abs() < 0.0001);
    }

    /// The magma spirit summons its fist instead of swinging at the target itself, so the summon
    /// point is the attack. It used to be clamped to the bare attack range from the spirit's
    /// centre while the range check that started the attack measured from the spirit's collider
    /// edge, which put the fist inside the spirit's own body and one radius short of anything it
    /// engaged.
    fn summoned_fist_reaches_the_target_the_summoner_engaged(target_radius: f32) {
        let context = context();
        let summoner_object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::MagmaSpirit,
            Vector3::ZERO,
            &context,
        );
        summoner_object.add_collider(CircleCollider::new(
            &summoner_object,
            SUMMONER_RADIUS,
            false,
        ));

        // the furthest the spirit ever attacks from: MoveState hands over to AttackState at an
        // edge distance of attackRange - 0.1, and AttackState never closes in
        let center_distance = SUMMONER_RADIUS + target_radius + (ATTACK_RANGE - 0.1);
        let target = GameObject::new(
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(center_distance, 0.0, 0.0),
            &context,
        );
        target.add_collider(CircleCollider::new(&target, target_radius, false));

        assert!(
            combat_range::contains(&summoner_object, &target, ATTACK_RANGE as f64),
            "the spirit considers the target in range and spends its attack interval on it"
        );

        let fist = summon_once(
            &context,
            &summoner_object,
            &target,
            Some(target_radius),
            3.0,
            ATTACK_RANGE,
            3.5,
        );

        assert_eq!(fist.get_type(), PrefabType::MagmaFist);
        assert_eq!(fist.get_master(), Master::LeftPlayer);
        // the fist carries only a trigger collider, so its own reach starts at its centre
        let gap_to_target_edge =
            fist.get_position().distance(target.get_position()) - target_radius as f64;
        assert!(
            gap_to_target_edge <= FIST_ATTACK_RANGE,
            "the fist has to cover the target it was summoned at, gap {gap_to_target_edge}"
        );
    }

    #[test]
    fn summoned_fist_reaches_a_small_target_the_summoner_engaged() {
        summoned_fist_reaches_the_target_the_summoner_engaged(0.5);
    }

    #[test]
    fn summoned_fist_reaches_a_large_target_the_summoner_engaged() {
        summoned_fist_reaches_the_target_the_summoner_engaged(1.5);
    }

    #[test]
    fn summon_point_is_clamped_to_the_edge_of_the_summoners_reach() {
        let target_radius = 1.5;
        let context = context();
        let summoner_object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::MagmaSpirit,
            Vector3::new(2.0, 0.0, 3.0),
            &context,
        );
        summoner_object.add_collider(CircleCollider::new(
            &summoner_object,
            SUMMONER_RADIUS,
            false,
        ));

        // the target's centre sits past the summon clamp while its edge is still inside the range
        let center_distance = SUMMONER_RADIUS + target_radius + ATTACK_RANGE;
        let target = GameObject::new(
            Master::RightPlayer,
            PrefabType::RockGolem,
            Vector3::new(2.0 + center_distance, 0.0, 3.0),
            &context,
        );
        target.add_collider(CircleCollider::new(&target, target_radius, false));

        let fist = summon_once(
            &context,
            &summoner_object,
            &target,
            Some(target_radius),
            3.0,
            ATTACK_RANGE,
            3.5,
        );

        assert!(
            (fist.get_position().distance(summoner_object.get_position())
                - (SUMMONER_RADIUS + ATTACK_RANGE) as f64)
                .abs()
                < 1e-4,
            "clamped to the summoner's collider edge plus its attack range"
        );
        assert!(
            fist.get_position().distance(target.get_position()) - target_radius as f64 <= 0.0001,
            "which is exactly where the target's edge is"
        );
    }
}
