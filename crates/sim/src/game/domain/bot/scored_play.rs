//! Port of `J/game/domain/bot/ScoredPlay.java`.

use std::cmp::Ordering;

use crate::game::domain::bot::bot_brain::InputDecision;
use crate::game::domain::object::vector3::Vector3;

/// One candidate cast and how much the brain likes it.
///
/// `score` is value per mana before any noise; `noisy_score` is the score the candidate is
/// actually ranked by, after the tier's noise.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoredPlay {
    pub magic_id: i64,
    pub target: Vector3,
    pub cost: i32,
    pub score: f64,
    pub noisy_score: f64,
    pub rule_id: String,
    pub reason: String,
}

impl ScoredPlay {
    pub fn into_decision(self) -> InputDecision {
        InputDecision {
            magic_id: self.magic_id,
            target: self.target,
            rule_id: self.rule_id,
            reason: self.reason,
        }
    }
}

/// `plays.stream().max(Comparator.comparingDouble(ScoredPlay::noisyScore))`.
pub fn best_noisy(plays: Vec<ScoredPlay>) -> Option<ScoredPlay> {
    best_by(plays, |play| play.noisy_score)
}

/// `plays.stream().max(Comparator.comparingDouble(ScoredPlay::score))`.
pub fn best_score(plays: Vec<ScoredPlay>) -> Option<ScoredPlay> {
    best_by(plays, |play| play.score)
}

// Stream.max keeps the earlier of two equal elements (BinaryOperator.maxBy), unlike
// Iterator::max_by, which keeps the later.
fn best_by(plays: Vec<ScoredPlay>, key: impl Fn(&ScoredPlay) -> f64) -> Option<ScoredPlay> {
    let mut best: Option<ScoredPlay> = None;
    for play in plays {
        best = match best {
            Some(current) if key(&current).total_cmp(&key(&play)) != Ordering::Less => {
                Some(current)
            }
            _ => Some(play),
        };
    }
    best
}
