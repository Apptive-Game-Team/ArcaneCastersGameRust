//! Port of `J/game/domain/pve/PveInstallObject.java`.

use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

/// `max_hp` is `None` when the prefab's own parameter hp should be used unchanged, and an
/// override value when this installer (or an InstallObject action) needs a different boss hp.
#[derive(Debug, Clone, PartialEq)]
pub struct PveInstallObject {
    pub installer_id: String,
    pub prefab_type: PrefabType,
    pub master: Master,
    pub position: Vector3,
    pub max_hp: Option<i32>,
}
