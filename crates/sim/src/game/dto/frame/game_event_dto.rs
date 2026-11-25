use serde::{Deserialize, Serialize};

/// One thing that happened during a frame. The type tells the client how to read the ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEventDto {
    pub r#type: String,
    pub actor_id: i32,
    pub target_id: i32,
}

impl GameEventDto {
    pub fn hit(attacker_id: i32, target_id: i32) -> Self {
        Self {
            r#type: "hit".to_string(),
            actor_id: attacker_id,
            target_id,
        }
    }

    /// The trap has no target when it discharges with nobody left in range, so `target_id` is unused.
    pub fn shock(actor_id: i32) -> Self {
        Self {
            r#type: "shock".to_string(),
            actor_id,
            target_id: 0,
        }
    }

    pub fn summon_attack(actor_id: i32, summoned_id: i32) -> Self {
        Self {
            r#type: "summonAttack".to_string(),
            actor_id,
            target_id: summoned_id,
        }
    }
}
