use serde::{Deserialize, Serialize};

use crate::game::domain::debug::Gizmo;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

/// Created object information sent to the client. `type` is the prefab's enum constant name
/// (`"FireShot"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedObjectDto {
    pub id: i32,
    pub r#type: PrefabType,
    pub position: Vector3,
    pub master: Master,
    pub gizmos: Vec<Gizmo>,
}

impl CreatedObjectDto {
    pub fn new(
        id: i32,
        r#type: PrefabType,
        position: Vector3,
        master: Master,
        gizmos: Vec<Gizmo>,
    ) -> Self {
        Self {
            id,
            r#type,
            position,
            master,
            gizmos,
        }
    }
}
