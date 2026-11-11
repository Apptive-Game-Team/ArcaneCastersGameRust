//! Port of `J/game/domain/object/component/mob/statemachine/attacker/SeaSerpentMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::util::combat_range;

pub const HYDRO_PUMP_PROJECTILE: &str = "SeaSerpentHydroPump";
pub const HYDRO_PUMP_DURATION: f32 = 0.35;
pub const HYDRO_PUMP_MUZZLE_HEIGHT: f32 = 1.6;

pub struct SeaSerpentMob {
    parent: BehaviorMob,
}

impl SeaSerpentMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        beam_width: f32,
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
                beam_width,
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
        beam_width: f32,
    ) -> Self {
        let serpent = game_object.downgrade();
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            let Some(serpent) = serpent.upgrade() else {
                return false;
            };
            fire_hydro_pump(&serpent, target, damage, attack_range, beam_width)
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
                true,
            ),
        }
    }
}

/// One beam from the serpent through its primary target. It hurts every enemy whose body touches
/// the line, in the air or on the ground, and each hit lands when the beam's visual arrives.
pub fn fire_hydro_pump(
    sea_serpent: &GameObject,
    primary_target: &GameObject,
    damage: i32,
    attack_range: f32,
    beam_width: f32,
) -> bool {
    let ground_origin = sea_serpent.get_position().grounded();
    let direction = primary_target
        .get_position()
        .grounded()
        .subtract(ground_origin)
        .normalize();
    if direction == Vector3::ZERO {
        return false;
    }
    let beam_length = combat_range::reach_from(sea_serpent, attack_range);
    let ground_end = ground_origin.plus(direction.multiply(beam_length));
    let visual_origin = sea_serpent
        .get_position()
        .plus_xyz(0.0, HYDRO_PUMP_MUZZLE_HEIGHT, 0.0);
    let visual_end = ground_end.with_y(primary_target.get_position().y);

    let attack_info =
        AttackInfo::with_elements(damage, sea_serpent.element_total()).with_attacker(sea_serpent);
    let game_context = sea_serpent.get_game_context();
    for candidate in game_context.get_active_game_objects() {
        if !target_relation::can_attack(sea_serpent, &candidate) {
            continue;
        }
        let Some(damageable) = candidate.get_component::<dyn Damageable>() else {
            continue;
        };
        let target_radius = candidate
            .get_first_circle_collider()
            .and_then(|collider| collider.as_circle().map(|circle| circle.get_radius()))
            .unwrap_or(0.0);
        if distance_to_segment(
            candidate.get_position().grounded(),
            ground_origin,
            ground_end,
        ) > (beam_width + target_radius) as f64
        {
            continue;
        }
        damageable.on_damaged_with_delay(attack_info.clone(), HYDRO_PUMP_DURATION);
    }
    projection::create_projection_between_positions(
        &game_context,
        visual_origin,
        visual_end,
        HYDRO_PUMP_PROJECTILE,
        HYDRO_PUMP_DURATION,
    );
    projection::create_projection_from_object(
        &game_context,
        sea_serpent,
        visual_end,
        "SprayRelease",
        HYDRO_PUMP_DURATION,
    );
    sea_serpent.set_status(Status::Attack);
    true
}

pub fn distance_to_segment(point: Vector3, start: Vector3, end: Vector3) -> f64 {
    let segment = end.subtract(start);
    let length_squared = segment.dot(segment);
    if length_squared == 0.0 {
        return point.distance(start);
    }
    let progress = (point.subtract(start).dot(segment) / length_squared).clamp(0.0, 1.0);
    let closest = start.plus(segment.multiply(progress));
    point.distance(closest)
}

impl AsBehaviorMob for SeaSerpentMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(SeaSerpentMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
    use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
    use crate::game::service::game_context::GameContext;

    fn enemy_at(
        context: &GameContext,
        master: Master,
        position: Vector3,
    ) -> (GameObjectRef, Rc<RecordingDamageable>) {
        let target = detached(context, master, PrefabType::FireSlime, position);
        target.set_status(Status::Idle);
        context
            .get_game_session_data()
            .push_game_object(target.clone());
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        target.add_collider(CircleCollider::new(&target, 0.25, false));
        (target, damageable)
    }

    #[test]
    fn hydro_pump_damages_every_enemy_inside_the_line_including_air_targets() {
        let context = context();
        let sea_serpent = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockGolem,
            Vector3::ZERO,
        );
        sea_serpent.set_status(Status::Idle);
        context
            .get_game_session_data()
            .push_game_object(sea_serpent.clone());
        sea_serpent.set_element(ElementType::Water);
        sea_serpent.add_collider(CircleCollider::new(&sea_serpent, 1.2, false));
        let (ground_target, ground_damageable) =
            enemy_at(&context, Master::RightPlayer, Vector3::new(4.0, 0.0, 0.0));
        let (_air_target, air_damageable) =
            enemy_at(&context, Master::RightPlayer, Vector3::new(4.0, 2.0, 0.0));
        let (_outside_beam, outside_damageable) =
            enemy_at(&context, Master::RightPlayer, Vector3::new(4.0, 0.0, 2.0));
        let (_friendly, friendly_damageable) =
            enemy_at(&context, Master::LeftPlayer, Vector3::new(3.0, 0.0, 0.0));
        context.drain_events::<ProjectileDto>();

        assert!(fire_hydro_pump(&sea_serpent, &ground_target, 16, 7.0, 1.0));

        for damageable in [&ground_damageable, &air_damageable] {
            let hits = damageable.hits.borrow();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].0.get_damage(), 16);
            assert_eq!(hits[0].1, 0.35);
        }
        assert!(outside_damageable.hits.borrow().is_empty());
        assert!(friendly_damageable.hits.borrow().is_empty());
        let position = |x, y, z| ProjectileTarget::Position(PositionProjectileTarget { x, y, z });
        assert_eq!(
            context.drain_events::<ProjectileDto>(),
            vec![
                ProjectileDto {
                    r#type: HYDRO_PUMP_PROJECTILE.to_string(),
                    start: position(0.0, 1.6, 0.0),
                    end: position(8.2, 0.0, 0.0),
                    duration: HYDRO_PUMP_DURATION,
                    width: 0.0,
                },
                ProjectileDto {
                    r#type: "SprayRelease".to_string(),
                    start: ProjectileTarget::Reference(ReferenceProjectileTarget {
                        id: sea_serpent.get_id(),
                    }),
                    end: position(8.2, 0.0, 0.0),
                    duration: HYDRO_PUMP_DURATION,
                    width: 0.0,
                }
            ]
        );
        assert_eq!(sea_serpent.get_status(), Status::Attack);
    }
}
