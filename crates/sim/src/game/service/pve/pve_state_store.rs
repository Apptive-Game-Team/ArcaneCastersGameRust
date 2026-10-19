//! Port of `J/game/service/pve/PveStateStore.java`.

use std::collections::HashMap;

use crate::game::dto::pve::pve_state_dto::PveStateDto;

pub const BGM: &str = "bgm";

/// The PVE state channels of one match: channel name to its latest value and seq. Channel names
/// are plain strings, so a new channel needs no change here. The game loop thread owns it.
#[derive(Debug, Default)]
pub struct PveStateStore {
    states: HashMap<String, PveStateDto>,
    last_seq: i32,
}

impl PveStateStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets `channel` to `value` and returns the new state with the next seq. Returns `None`,
    /// without raising seq, when the channel already holds that value.
    pub fn set(&mut self, channel: &str, value: Option<&str>) -> Option<PveStateDto> {
        if let Some(current) = self.states.get(channel)
            && current.value.as_deref() == value
        {
            return None;
        }
        self.last_seq += 1;
        let next = PveStateDto::new(channel, value, self.last_seq);
        self.states.insert(channel.to_string(), next.clone());
        Some(next)
    }

    /// Every channel set so far, ordered by seq.
    pub fn snapshot(&self) -> Vec<PveStateDto> {
        let mut result: Vec<PveStateDto> = self.states.values().cloned().collect();
        result.sort_by_key(|state| state.seq);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_seq_counts_changes_across_channels_and_skips_unchanged_values() {
        let mut store = PveStateStore::new();

        assert_eq!(
            store.set("bgm", Some("boss")),
            Some(PveStateDto::new("bgm", Some("boss"), 1))
        );
        assert_eq!(
            store.set("weather", Some("rain")),
            Some(PveStateDto::new("weather", Some("rain"), 2))
        );
        assert_eq!(store.set("bgm", Some("boss")), None);
        assert_eq!(
            store.set("bgm", None),
            Some(PveStateDto::new("bgm", None, 3))
        );

        assert_eq!(
            store.snapshot(),
            vec![
                PveStateDto::new("weather", Some("rain"), 2),
                PveStateDto::new("bgm", None, 3),
            ]
        );
    }
}
