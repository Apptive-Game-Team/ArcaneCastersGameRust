//! Port of `J/bot/llm/LlmCandidates.java`.

use ac_sim::game::domain::object::vector3::Vector3;

use super::llm_json::LlmJsonMap;

pub const WAIT: &str = "wait";

/// The closed menu one LLM request chooses from, built by code from a bot snapshot.
///
/// Each option is a complete play: one magic and the point it lands on, keyed `p0..pN`. The model
/// never writes a magic id or a coordinate. It picks a key, and the key maps back to what code put
/// behind it, so the worst a wrong answer can do is pick a legal but poor play. [`WAIT`] is
/// offered only when `wait_description` is set.
///
/// `wait_description` is what waiting buys this turn, or `None` when waiting is not offered;
/// `state` is a compact JSON-ready description of the board, for the provider's state field.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmCandidates {
    plays: Vec<(String, Play)>,
    wait_description: Option<String>,
    state: LlmJsonMap,
}

/// One magic cast at one point, described in words the model reads without the code.
///
/// `base_damage` is the damage the play lands on the enemy base and `unit_damage` the damage on
/// enemy units, both 0 for a summon. `aims` are where the card may land, keyed for the model's aim
/// question; empty when the point is fixed by code. `target` is the point used when no aim is
/// chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Play {
    pub magic_id: i64,
    pub magic_name: String,
    pub mana_cost: i32,
    pub target: Vector3,
    pub description: String,
    pub summon: bool,
    pub base_damage: f64,
    pub unit_damage: f64,
    pub aims: Vec<(String, Aim)>,
}

/// One place a card may land, described by what is there rather than by coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Aim {
    pub description: String,
    pub target: Vector3,
}

impl Play {
    /// A damage-free play with no aims, as the shorter Java constructors make.
    pub fn simple(magic_id: i64, magic_name: &str, mana_cost: i32, target: Vector3) -> Self {
        Self {
            magic_id,
            magic_name: magic_name.to_string(),
            mana_cost,
            target,
            description: String::new(),
            summon: false,
            base_damage: 0.0,
            unit_damage: 0.0,
            aims: Vec::new(),
        }
    }

    pub fn aim(&self, aim_key: &str) -> Option<&Aim> {
        self.aims
            .iter()
            .find(|(key, _)| key == aim_key)
            .map(|(_, aim)| aim)
    }

    /// The point the chosen aim names, or `target` when the aim is unknown or absent.
    pub fn target_for(&self, aim_key: Option<&str>) -> Vector3 {
        aim_key
            .and_then(|key| self.aim(key))
            .map_or(self.target, |aim| aim.target)
    }
}

impl LlmCandidates {
    pub fn new(
        plays: Vec<(String, Play)>,
        wait_description: Option<String>,
        state: LlmJsonMap,
    ) -> Self {
        Self {
            plays,
            wait_description,
            state,
        }
    }

    /// Play key to play, in the order they were offered.
    pub fn plays(&self) -> &[(String, Play)] {
        &self.plays
    }

    pub fn play(&self, key: &str) -> Option<&Play> {
        self.plays
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, play)| play)
    }

    pub fn wait_description(&self) -> Option<&str> {
        self.wait_description.as_deref()
    }

    pub fn state(&self) -> &LlmJsonMap {
        &self.state
    }

    /// True when at least one play asks where it should land.
    pub fn asks_aims(&self) -> bool {
        self.plays.iter().any(|(_, play)| play.aims.len() > 1)
    }

    pub fn offers_wait(&self) -> bool {
        self.wait_description.is_some()
    }

    /// False when there is no play at all, in which case no request is sent.
    pub fn has_plays(&self) -> bool {
        !self.plays.is_empty()
    }

    /// Play key to description, [`WAIT`] last when offered.
    pub fn criteria(&self) -> LlmJsonMap {
        let mut criteria = LlmJsonMap::new();
        for (key, play) in &self.plays {
            criteria.put(key.as_str(), play.description.as_str());
        }
        if let Some(wait) = &self.wait_description {
            criteria.put(WAIT, wait.as_str());
        }
        criteria
    }

    /// The description behind a key, [`WAIT`] included, or `None` for an unknown key.
    pub fn describe(&self, key: Option<&str>) -> Option<&str> {
        let key = key?;
        if key == WAIT {
            return self.wait_description();
        }
        self.play(key).map(|play| play.description.as_str())
    }
}
