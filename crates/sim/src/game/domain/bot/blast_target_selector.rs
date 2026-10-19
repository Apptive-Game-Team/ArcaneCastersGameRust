//! Port of `J/game/domain/bot/BlastTargetSelector.java`.

use crate::game::domain::bot::enemy_threat::EnemyThreat;
use crate::game::domain::object::vector3::Vector3;

/// Damage on the enemy player counts for more than damage on a summon: it wins the game.
pub const PLAYER_CORE_WEIGHT: f64 = 2.0;

/// Where to cast and what the blast is expected to do there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Impact {
    /// Where to cast.
    pub center: Vector3,
    /// Weighted damage the blast is expected to convert.
    pub expected_damage: f64,
    /// How many enemies fall inside the blast radius.
    pub covered_count: i32,
    /// How many of those the blast is expected to finish off.
    pub lethal_count: i32,
}

/// Picks where an offensive spell should land.
///
/// Instead of always aiming at the closest enemy, every reachable enemy position is treated as a
/// candidate blast centre and scored by the damage the blast would actually convert: capped at
/// each covered target's remaining hit points, so a large spell is not wasted on a dying slime,
/// and weighted up when it reaches the enemy player, which is what ends the match.
pub fn best_impact(
    threats: &[EnemyThreat],
    cast_origin: Vector3,
    cast_range: f64,
    blast_radius: f64,
    damage_per_target: f64,
) -> Option<Impact> {
    let mut best: Option<Impact> = None;
    for candidate in threats {
        if candidate.position.distance(cast_origin) > cast_range {
            continue;
        }

        let impact = impact_at(candidate.position, threats, blast_radius, damage_per_target);
        if best.is_none_or(|current| is_better(&impact, &current, cast_origin)) {
            best = Some(impact);
        }
    }
    best
}

fn impact_at(
    center: Vector3,
    threats: &[EnemyThreat],
    blast_radius: f64,
    damage_per_target: f64,
) -> Impact {
    let mut damage = 0.0;
    let mut covered = 0;
    let mut lethal = 0;
    for threat in threats {
        if threat.position.distance(center) > blast_radius {
            continue;
        }
        covered += 1;
        let converted = damage_per_target.min(threat.hp as f64);
        damage += if threat.player_core {
            converted * PLAYER_CORE_WEIGHT
        } else {
            converted
        };
        if !threat.player_core && damage_per_target >= threat.hp as f64 {
            lethal += 1;
        }
    }
    Impact {
        center,
        expected_damage: damage,
        covered_count: covered,
        lethal_count: lethal,
    }
}

fn is_better(candidate: &Impact, current: &Impact, cast_origin: Vector3) -> bool {
    if candidate.expected_damage != current.expected_damage {
        return candidate.expected_damage > current.expected_damage;
    }
    if candidate.covered_count != current.covered_count {
        return candidate.covered_count > current.covered_count;
    }
    // Equal value: hit the closer cluster first, it reaches the bot's own side sooner.
    candidate.center.distance(cast_origin) < current.center.distance(cast_origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAST_ORIGIN: Vector3 = Vector3::new(1.0, 0.0, 5.0);

    fn threat(id: i32, x: f32, z: f32, hp: i32) -> EnemyThreat {
        let position = Vector3::new(x, 0.0, z);
        EnemyThreat {
            object_id: id,
            position,
            hp,
            distance_to_defended_position: position.distance(CAST_ORIGIN),
            player_core: false,
            strength: 1.0,
        }
    }

    #[test]
    fn prefers_the_cluster_over_the_nearest_single_enemy() {
        let lone = threat(1, 4.0, 5.0, 20);
        let cluster_a = threat(2, 8.0, 5.0, 20);
        let cluster_b = threat(3, 8.5, 5.0, 20);
        let cluster_c = threat(4, 9.9, 5.0, 20);

        let impact = best_impact(
            &[lone, cluster_a, cluster_b, cluster_c],
            CAST_ORIGIN,
            18.0,
            1.5,
            5.0,
        )
        .unwrap();

        assert_eq!(impact.covered_count, 3);
        assert_eq!(impact.center.get_x(), 8.5);
    }

    #[test]
    fn caps_converted_damage_at_remaining_hit_points_so_overkill_does_not_win() {
        let almost_dead = threat(1, 4.0, 5.0, 2);
        let healthy = threat(2, 12.0, 5.0, 40);

        let impact = best_impact(&[almost_dead, healthy], CAST_ORIGIN, 18.0, 0.5, 20.0).unwrap();

        assert_eq!(impact.center.get_x(), 12.0);
        assert_eq!(impact.expected_damage, 20.0);
    }

    #[test]
    fn weights_damage_on_the_enemy_player_above_the_same_damage_on_a_summon() {
        let summon = threat(1, 4.0, 5.0, 100);
        let player_core = EnemyThreat {
            object_id: 2,
            position: Vector3::new(17.0, 0.0, 5.0),
            hp: 100,
            distance_to_defended_position: 16.0,
            player_core: true,
            strength: 1.0,
        };

        let impact = best_impact(&[summon, player_core], CAST_ORIGIN, 18.0, 0.5, 15.0).unwrap();

        assert_eq!(impact.center.get_x(), 17.0);
        assert_eq!(impact.expected_damage, 15.0 * PLAYER_CORE_WEIGHT);
    }

    #[test]
    fn reports_no_impact_when_every_enemy_is_out_of_cast_range() {
        let impact = best_impact(&[threat(1, 15.0, 5.0, 20)], CAST_ORIGIN, 9.0, 1.5, 5.0);

        assert!(impact.is_none());
    }

    #[test]
    fn counts_covered_enemies_the_blast_would_finish_off() {
        let impact = best_impact(
            &[threat(1, 6.0, 5.0, 2), threat(2, 6.5, 5.0, 30)],
            CAST_ORIGIN,
            18.0,
            1.5,
            5.0,
        )
        .unwrap();

        assert_eq!(impact.covered_count, 2);
        assert_eq!(impact.lethal_count, 1);
    }
}
