//! Port of `J/game/domain/bot/PlacementPlanner.java`.

use crate::game::config::game_config;
use crate::game::domain::bot::threat_assessment::ThreatAssessment;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::util::random::RandomGenerator;

/// Fraction of the gap to the nearest threat at which a blocker is dropped.
pub const INTERCEPT_GAP_FRACTION: f64 = 0.6;

/// Fraction of the cast range used when there is nothing to intercept.
pub const ADVANCE_RANGE_FRACTION: f64 = 0.9;

/// Lane spread applied when advancing, so repeated summons do not stack on one point.
pub const ADVANCE_LANE_JITTER: f64 = 1.5;

/// Chooses where a summon or structure should be dropped.
///
/// Placement used to be a uniformly random point in the half-disc facing the enemy, which
/// scattered blockers across lanes the fight was not in. The planner instead puts the object in
/// the contested lane: ahead of the bot when it is being pushed, so it intercepts, and further
/// forward when the field is clear, so it starts advancing.
///
/// Panics for `Master::None`, where Java throws `IllegalArgumentException`.
pub fn plan(
    caster_position: Vector3,
    cast_range: f64,
    bot_side: Master,
    threats: &ThreatAssessment,
    random: &mut dyn RandomGenerator,
) -> Vector3 {
    let forward = forward_direction(bot_side);
    let mut lane_z = threats.contested_lane_z();

    let offset;
    if threats.has_threats() {
        let gap = threats.threats()[0].distance_to_defended_position;
        offset = cast_range.min(gap * INTERCEPT_GAP_FRACTION);
    } else {
        offset = cast_range * ADVANCE_RANGE_FRACTION;
        lane_z += ((random.next_double() * 2.0 - 1.0) * ADVANCE_LANE_JITTER) as f32;
    }

    let desired = Vector3::new(
        caster_position.get_x() + forward * offset as f32,
        caster_position.get_y(),
        lane_z,
    );
    clamp_to_range(caster_position, clamp_to_map_bounds(desired), cast_range)
}

fn forward_direction(bot_side: Master) -> f32 {
    match bot_side {
        Master::LeftPlayer => 1.0,
        Master::RightPlayer => -1.0,
        other => panic!("Unknown botSide: {other:?}"),
    }
}

fn clamp_to_map_bounds(position: Vector3) -> Vector3 {
    Vector3::new(
        position.get_x().clamp(0.0, game_config::WIDTH as f32),
        position.get_y(),
        position.get_z().clamp(0.0, game_config::HEIGHT as f32),
    )
}

fn clamp_to_range(origin: Vector3, position: Vector3, range: f64) -> Vector3 {
    let distance = origin.distance(position);
    if distance <= range || distance == 0.0 {
        return position;
    }
    origin.plus(position.subtract(origin).normalize().multiply(range as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::util::random::JavaRandom;

    fn observe(
        enemy_side: Master,
        defended: Vector3,
        enemy_positions: &[Vector3],
    ) -> ThreatAssessment {
        let enemies: Vec<BotVisibleObject> = enemy_positions
            .iter()
            .enumerate()
            .map(|(index, position)| BotVisibleObject {
                id: index as i32,
                master: enemy_side,
                r#type: PrefabType::RockSlime,
                position: *position,
                hp: 10,
                mob: false,
                targetable: true,
            })
            .collect();
        ThreatAssessment::observe(&enemies, enemy_side, defended, 100)
    }

    fn threats_against_left(enemy_positions: &[Vector3]) -> ThreatAssessment {
        observe(
            Master::RightPlayer,
            game_config::LEFT_PLAYER_POSITION,
            enemy_positions,
        )
    }

    fn threats_against_right(enemy_positions: &[Vector3]) -> ThreatAssessment {
        observe(
            Master::LeftPlayer,
            game_config::RIGHT_PLAYER_POSITION,
            enemy_positions,
        )
    }

    #[test]
    fn drops_the_blocker_in_the_contested_lane_ahead_of_the_defended_player() {
        let threats = threats_against_left(&[Vector3::new(7.0, 0.0, 2.0)]);

        let placement = plan(
            game_config::LEFT_PLAYER_POSITION,
            6.0,
            Master::LeftPlayer,
            &threats,
            &mut JavaRandom::new(1),
        );

        assert_eq!(placement.get_z(), 2.0);
        assert!(placement.get_x() > game_config::LEFT_PLAYER_POSITION.get_x());
    }

    #[test]
    fn places_towards_the_enemy_for_the_right_side_bot() {
        let threats = threats_against_right(&[Vector3::new(11.0, 0.0, 8.0)]);

        let placement = plan(
            game_config::RIGHT_PLAYER_POSITION,
            6.0,
            Master::RightPlayer,
            &threats,
            &mut JavaRandom::new(1),
        );

        assert_eq!(placement.get_z(), 8.0);
        assert!(placement.get_x() < game_config::RIGHT_PLAYER_POSITION.get_x());
    }

    #[test]
    fn advances_towards_the_enemy_when_the_field_is_clear() {
        let threats = threats_against_left(&[]);

        let placement = plan(
            game_config::LEFT_PLAYER_POSITION,
            6.0,
            Master::LeftPlayer,
            &threats,
            &mut JavaRandom::new(1),
        );

        assert!(placement.get_x() > game_config::LEFT_PLAYER_POSITION.get_x() + 4.0);
    }

    #[test]
    fn never_places_outside_the_map_or_beyond_the_cast_range() {
        let threats = threats_against_right(&[Vector3::new(17.0, 0.0, 10.0)]);
        let caster = game_config::RIGHT_PLAYER_POSITION;

        let placement = plan(
            caster,
            18.0,
            Master::RightPlayer,
            &threats,
            &mut JavaRandom::new(1),
        );

        assert!((0.0..=game_config::WIDTH as f32).contains(&placement.get_x()));
        assert!((0.0..=game_config::HEIGHT as f32).contains(&placement.get_z()));
        assert!(caster.distance(placement) <= 18.0);
    }
}
