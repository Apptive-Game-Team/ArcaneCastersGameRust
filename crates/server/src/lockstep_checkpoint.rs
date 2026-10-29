//! 참가자의 실행 후 상태를 합의한다. 초기/입력 해시는 상태 checkpoint를 대신하지 않는다.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateCheckpoint {
    pub tick: u32,
    pub hash: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CheckpointLedger {
    participants: [i64; 2],
    votes: Vec<[Option<String>; 2]>,
    desynced: bool,
}
impl CheckpointLedger {
    pub fn new(participants: [i64; 2]) -> Self {
        Self {
            participants,
            votes: Vec::new(),
            desynced: false,
        }
    }
    pub fn ready(&self, next_tick: usize) -> bool {
        !self.desynced && (next_tick == 0 || self.agreed_at(next_tick - 1).is_some())
    }
    fn agreed_at(&self, tick: usize) -> Option<&str> {
        let votes = self.votes.get(tick)?;
        let mut agreed: Option<&str> = None;
        for (slot, user) in self.participants.iter().enumerate() {
            if *user <= 0 {
                continue;
            }
            let hash = votes[slot].as_deref()?;
            if agreed.is_some_and(|previous| previous != hash) {
                return None;
            }
            agreed = Some(hash);
        }
        agreed
    }
    pub fn submit(
        &mut self,
        uid: i64,
        checkpoint: StateCheckpoint,
        confirmed_count: usize,
    ) -> Result<(), &'static str> {
        let slot = self
            .participants
            .iter()
            .position(|id| *id == uid && uid > 0)
            .ok_or("not a checkpoint participant")?;
        let tick = checkpoint.tick as usize;
        if checkpoint.hash.len() != 64
            || !checkpoint
                .hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err("invalid checkpoint hash");
        }
        if tick >= confirmed_count || confirmed_count > 12_000 {
            return Err("unexpected checkpoint tick");
        }
        if self.desynced {
            return Err("desync");
        }
        if tick >= self.votes.len() {
            self.votes.resize(tick + 1, [None, None]);
        }
        let votes = &mut self.votes[tick];
        if votes[slot]
            .as_ref()
            .is_some_and(|hash| hash != &checkpoint.hash)
            || votes.iter().flatten().any(|hash| hash != &checkpoint.hash)
        {
            self.desynced = true;
            return Err("desync");
        }
        votes[slot] = Some(checkpoint.hash);
        Ok(())
    }
    pub fn agreed(&self) -> Vec<StateCheckpoint> {
        (0..self.votes.len())
            .map_while(|tick| {
                self.agreed_at(tick).map(|hash| StateCheckpoint {
                    tick: tick as u32,
                    hash: hash.to_owned(),
                })
            })
            .collect()
    }
    pub fn require_complete(&self, frames: usize) -> Result<(), &'static str> {
        if self.desynced {
            return Err("desync");
        }
        if frames == 0 || self.votes.len() != frames || self.agreed().len() != frames {
            return Err("checkpoint pending");
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn proof(tick: u32, byte: char) -> StateCheckpoint {
        StateCheckpoint {
            tick,
            hash: byte.to_string().repeat(64),
        }
    }
    #[test]
    fn all_humans_must_agree_before_the_next_tick_and_completion() {
        let mut ledger = CheckpointLedger::new([11, 22]);
        assert!(ledger.ready(0));
        assert!(!ledger.ready(1));
        assert!(ledger.submit(11, proof(0, 'a'), 0).is_err());
        ledger.submit(11, proof(0, 'a'), 1).unwrap();
        ledger.submit(11, proof(0, 'a'), 1).unwrap();
        assert!(!ledger.ready(1));
        assert!(ledger.require_complete(1).is_err());
        assert!(ledger.submit(33, proof(0, 'a'), 1).is_err());
        ledger.submit(22, proof(0, 'a'), 1).unwrap();
        assert!(ledger.ready(1));
        assert!(ledger.require_complete(1).is_ok());
        assert!(ledger.require_complete(2).is_err());
        ledger.submit(11, proof(1, 'b'), 2).unwrap();
        assert_eq!(ledger.submit(22, proof(1, 'c'), 2), Err("desync"));
        assert!(!ledger.ready(2));
        assert_eq!(ledger.require_complete(2), Err("desync"));
    }
    #[test]
    fn a_bot_is_replayed_by_the_human_and_spectators_cannot_vote() {
        let mut ledger = CheckpointLedger::new([-2, 11]);
        assert!(ledger.submit(-2, proof(0, 'a'), 1).is_err());
        ledger.submit(11, proof(0, 'a'), 1).unwrap();
        assert!(ledger.require_complete(1).is_ok());
        let encoded = serde_json::to_string(&ledger).unwrap();
        let restored: CheckpointLedger = serde_json::from_str(&encoded).unwrap();
        assert_eq!(ledger.agreed(), restored.agreed());
    }
    #[test]
    fn conflicting_retransmit_is_terminal_even_after_agreement() {
        let mut ledger = CheckpointLedger::new([11, -2]);
        ledger.submit(11, proof(0, 'a'), 1).unwrap();
        assert_eq!(ledger.submit(11, proof(0, 'b'), 1), Err("desync"));
        assert_eq!(ledger.require_complete(1), Err("desync"));
    }
}
