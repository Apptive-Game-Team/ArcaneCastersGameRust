//! Port of `J/game/domain/pve/PveSetBgmAction.java`.

/// Switches the match's background music to the track `bgm_key` names. `None` returns to the
/// battle scene's default track. Sets the "bgm" PVE state channel, so a client that reconnects
/// later still gets the current track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveSetBgmAction {
    pub bgm_key: Option<String>,
}
