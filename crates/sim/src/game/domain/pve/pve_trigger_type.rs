//! Port of `J/game/domain/pve/PveTriggerType.java`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PveTriggerType {
    /// Frame number >= trigger_value, counted in 20 ticks per second whatever the real tick rate
    /// is; target_installer_id unused.
    FrameNumGte,
    /// Elapsed seconds >= trigger_value; target_installer_id unused.
    SecondsGte,
    /// The target installer's hp <= trigger_value percent of its max hp, and it is still alive.
    InstallerHpPercentLte,
    /// The target installer's object is terminal (destroyed or hp <= 0); trigger_value ignored.
    InstallerDestroyed,
}

impl PveTriggerType {
    /// `PveTriggerType.valueOf(name)`.
    pub fn value_of(name: &str) -> Option<Self> {
        match name {
            "FrameNumGte" => Some(Self::FrameNumGte),
            "SecondsGte" => Some(Self::SecondsGte),
            "InstallerHpPercentLte" => Some(Self::InstallerHpPercentLte),
            "InstallerDestroyed" => Some(Self::InstallerDestroyed),
            _ => None,
        }
    }
}
