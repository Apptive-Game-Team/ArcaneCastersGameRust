//! Port of `J/game/domain/bot/PlacementPlanner.java`.

use crate::game::config::game_config;
use crate::game::domain::bot::threat_assessment::{self, ThreatAssessment};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::util::random::RandomGenerator;

/// Fraction of the gap to the nearest threat at which a blocker is dropped.
pub const INTERCEPT_GAP_FRACTION: f64 = 0.6;

/// Fraction of the cast range used when there is nothing to intercept.
pub const ADVANCE_RANGE_FRACTION: f64 = 0.9;

/// Lane spread applied when advancing, so repeated summons do not stack on one point.
pub const ADVANCE_LANE_JITTER: f64 = 1.5;

/// Where a ranged unit goes when intercepting: behind the point a blocker would hold.
pub const RANGED_INTERCEPT_GAP_FRACTION: f64 = 0.35;

/// Where a ranged unit goes when advancing: short of where a blocker would be sent.
pub const RANGED_ADVANCE_RANGE_FRACTION: f64 = 0.6;

/// `strongest_lane`: defend the single most pressured lane rather than the average of all.
/// `ranged`: the unit attacks from range and should stand behind the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub strongest_lane: bool,
    pub ranged: bool,
}

impl Options {
    /// How every bot placed before placement options existed.
    pub const BASIC: Options = Options {
        strongest_lane: false,
        ranged: false,
    };

    pub const fn new(strongest_lane: bool, ranged: bool) -> Self {
        Self {
            strongest_lane,
            ranged,
        }
    }
}

/// Chooses where a summon or structure should be dropped.
///
/// Placement used to be a uniformly random point in the half-disc facing the enemy, which
/// scattered blockers across lanes the fight was not in. The planner instead puts the object in
/// the contested lane: ahead of the bot when it is being pushed, so it intercepts, and further
/// forward when the field is clear, so it starts advancing.
///
/// How well it reads the field depends on the bot: [`Options`] says whether it picks the single
/// strongest lane and whether the unit being placed is a ranged one that belongs behind the line.
///
/// Panics for `Master::None`, where Java throws `IllegalArgumentException`.
pub fn plan(
    caster_position: Vector3,
    cast_range: f64,
    bot_side: Master,
    threats: &ThreatAssessment,
    random: &mut dyn RandomGenerator,
) -> Vector3 {
    plan_with_options(
        caster_position,
        cast_range,
        bot_side,
        threats,
        Options::BASIC,
        random,
    )
}

/// Java's six-argument `plan`, with [`Options`].
pub fn plan_with_options(
    caster_position: Vector3,
    cast_range: f64,
    bot_side: Master,
    threats: &ThreatAssessment,
    options: Options,
    random: &mut dyn RandomGenerator,
) -> Vector3 {
    let forward = forward_direction(bot_side);
    let mut lane_z = if options.strongest_lane {
        threats.strongest_lane_z()
    } else {
        threats.contested_lane_z()
    };

    let offset;
    if threats.has_threats() {
        let gap = intercept_gap(threats, lane_z, options.strongest_lane);
        let fraction = if options.ranged {
            RANGED_INTERCEPT_GAP_FRACTION
        } else {
            INTERCEPT_GAP_FRACTION
        };
        offset = cast_range.min(gap * fraction);
    } else {
        offset = cast_range
            * if options.ranged {
                RANGED_ADVANCE_RANGE_FRACTION
            } else {
                ADVANCE_RANGE_FRACTION
            };
        lane_z += ((random.next_double() * 2.0 - 1.0) * ADVANCE_LANE_JITTER) as f32;
    }

    let desired = Vector3::new(
        caster_position.get_x() + forward * offset as f32,
        caster_position.get_y(),
        lane_z,
    );
    clamp_to_range(caster_position, clamp_to_map_bounds(desired), cast_range)
}

// The nearest threat sets how far out to meet it. Defending one lane, that is the nearest threat
// in that lane: meeting a closer one in the other lane would put the blocker short of its own.
fn intercept_gap(threats: &ThreatAssessment, lane_z: f32, lane_only: bool) -> f64 {
    let mut nearest = &threats.threats()[0];
    if lane_only {
        nearest = threats
            .threats()
            .iter()
            .filter(|threat| !threat.player_core)
            .find(|threat| {
                ((threat.position.get_z() - lane_z).abs() as f64)
                    <= threat_assessment::LANE_GROUPING_GAP
            })
            .unwrap_or(nearest);
    }
    nearest.distance_to_defended_position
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

    // 원거리 유닛은 근접 유닛이 막을 자리보다 뒤에 선다.
    #[test]
    fn places_a_ranged_unit_behind_where_a_blocker_would_stand() {
        let threats = threats_against_left(&[Vector3::new(9.0, 0.0, 5.0)]);
        let caster = game_config::LEFT_PLAYER_POSITION;

        let blocker = plan_with_options(
            caster,
            10.0,
            Master::LeftPlayer,
            &threats,
            Options::new(false, false),
            &mut JavaRandom::new(1),
        );
        let ranged = plan_with_options(
            caster,
            10.0,
            Master::LeftPlayer,
            &threats,
            Options::new(false, true),
            &mut JavaRandom::new(1),
        );

        assert!(ranged.get_x() > caster.get_x());
        assert!(ranged.get_x() < blocker.get_x());
    }

    #[test]
    fn defends_the_strongest_lane_instead_of_the_middle_between_two() {
        let threats = threats_against_left(&[
            Vector3::new(4.0, 0.0, 1.0),
            Vector3::new(4.0, 0.0, 1.5),
            Vector3::new(4.0, 0.0, 9.0),
        ]);

        let averaged = plan_with_options(
            game_config::LEFT_PLAYER_POSITION,
            10.0,
            Master::LeftPlayer,
            &threats,
            Options::BASIC,
            &mut JavaRandom::new(1),
        );
        let strongest = plan_with_options(
            game_config::LEFT_PLAYER_POSITION,
            10.0,
            Master::LeftPlayer,
            &threats,
            Options::new(true, false),
            &mut JavaRandom::new(1),
        );

        assert!((3.0..=5.0).contains(&averaged.get_z()));
        assert!(strongest.get_z() < 2.0);
    }
}
