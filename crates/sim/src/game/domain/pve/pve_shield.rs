//! Port of `J/game/domain/pve/PveShield.java`.

/// `installer_id` takes no damage while at least one of its source installers is installed and
/// not destroyed. A scenario may list several rows for one `installer_id`, one per source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveShield {
    pub installer_id: String,
    pub source_installer_id: String,
}
