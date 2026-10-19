//! Port of `J/game/domain/bot/MobClusterComboRule.java`.

use crate::game::domain::bot::bot_capability::BotCapability;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::priority_rule::PriorityRule;
use crate::game::domain::bot::scored_play::{self, ScoredPlay};
use crate::game::domain::bot::think_context::ThinkContext;
use crate::game::domain::object::vector3::Vector3;

pub const RULE_ID: &str = "combo.mob-cluster";
pub const CLUSTER_RADIUS: f64 = 2.5;
pub const CLUSTER_MIN_MOBS: usize = 3;

/// An explosion on the biggest knot of enemy mobs within reach.
pub struct MobClusterComboRule;

impl PriorityRule for MobClusterComboRule {
    fn capability(&self) -> BotCapability {
        BotCapability::MobClusterCombo
    }

    fn find(&self, context: &ThinkContext<'_>) -> Option<ScoredPlay> {
        let enemy_mobs: Vec<BotVisibleObject> = context
            .objects
            .iter()
            .filter(|object| object.master == context.enemy_side && object.mob && object.targetable)
            .copied()
            .collect();
        if enemy_mobs.len() < CLUSTER_MIN_MOBS {
            return None;
        }

        let mut candidates: Vec<ScoredPlay> = Vec::new();
        for magic in context.hand {
            if !magic.is_explosion() {
                continue;
            }
            let cost = context.spell_stats.mana_cost(magic.as_ref());
            if cost > context.mana {
                continue;
            }
            if let Some(cluster) = find_best_cluster(
                &enemy_mobs,
                context.player_pos,
                context.spell_stats.cast_range(magic.as_ref()),
            ) {
                candidates.push(context.scored(
                    magic,
                    cluster.center,
                    cost,
                    cluster.count as f64 / cost as f64,
                    RULE_ID,
                    format!(
                        "{} targets a cluster of {} enemy mobs.",
                        magic.class_name(),
                        cluster.count
                    ),
                ));
            }
        }
        scored_play::best_noisy(candidates)
    }
}

struct Cluster {
    center: Vector3,
    count: usize,
}

fn find_best_cluster(
    mobs: &[BotVisibleObject],
    player_pos: Vector3,
    cast_range: f64,
) -> Option<Cluster> {
    let within = |center: Vector3| -> Vec<&BotVisibleObject> {
        mobs.iter()
            .filter(|mob| mob.position.distance(center) <= CLUSTER_RADIUS)
            .collect()
    };
    let mut best: Option<Cluster> = None;
    for anchor in mobs {
        let cluster = within(anchor.position);
        if cluster.len() < CLUSTER_MIN_MOBS {
            continue;
        }
        let initial_center = average_position(&cluster);
        let cluster = within(initial_center);
        if cluster.len() < CLUSTER_MIN_MOBS {
            continue;
        }
        let center = average_position(&cluster);
        if center.distance(player_pos) > cast_range {
            continue;
        }
        let candidate = Cluster {
            center,
            count: cluster.len(),
        };
        let better = match &best {
            None => true,
            Some(current) => {
                candidate.count > current.count
                    || (candidate.count == current.count
                        && candidate.center.distance(player_pos)
                            < current.center.distance(player_pos))
            }
        };
        if better {
            best = Some(candidate);
        }
    }
    best
}

fn average_position(objects: &[&BotVisibleObject]) -> Vector3 {
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut z = 0.0_f32;
    for object in objects {
        x += object.position.get_x();
        y += object.position.get_y();
        z += object.position.get_z();
    }
    let count = objects.len() as f32;
    Vector3::new(x / count, y / count, z / count)
}
