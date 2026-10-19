use serde::{Deserialize, Serialize};

use super::created_object_dto::CreatedObjectDto;
use super::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::updated_object_dto::UpdatedObjectDto;

/// Object information sent to the client.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ObjectsInfoDto {
    pub create: Vec<CreatedObjectDto>,
    pub update: Vec<UpdatedObjectDto>,
    pub projectile: Vec<ProjectileDto>,
}
