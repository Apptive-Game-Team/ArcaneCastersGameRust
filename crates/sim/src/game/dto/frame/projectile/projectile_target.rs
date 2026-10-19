use serde::{Deserialize, Serialize};

use super::position_projectile_target::PositionProjectileTarget;
use super::reference_projectile_target::ReferenceProjectileTarget;

/// Where a projectile starts or ends. Java has an empty base class with two subclasses that each
/// carry a `targetType` discriminator; the client dispatches on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "targetType")]
pub enum ProjectileTarget {
    #[serde(rename = "position")]
    Position(PositionProjectileTarget),
    #[serde(rename = "reference")]
    Reference(ReferenceProjectileTarget),
}
