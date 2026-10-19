//! Port of `J/game/util/RaycastHit.java`.

use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::vector3::Vector3;

/// Unity 의 `RaycastHit` 처럼 ray 가 닿은 오브젝트와, ray 시작점에서 그 오브젝트의 표면에 닿은
/// 지점까지의 거리, 그 지점을 담는다.
#[derive(Clone)]
pub struct RaycastHit {
    pub game_object: GameObjectRef,
    pub distance: f32,
    pub point: Vector3,
}
