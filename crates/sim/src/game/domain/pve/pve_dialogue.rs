//! Port of `J/game/domain/pve/PveDialogue.java`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveDialogue {
    pub key: String,
    pub lines: Vec<String>,
}
