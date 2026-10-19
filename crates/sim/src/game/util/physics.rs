//! Port of `J/game/util/Physics.java`.

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::raycast_hit::RaycastHit;

/// Spatial queries over the session's objects. `GameContext` holds one (`SimplePhysics` unless a
/// test or a capture context swaps it).
pub trait Physics {
    /// `overlapSphereAll(GameObject, float)`
    fn overlap_sphere_all_of(&self, object: &GameObject, radius: f32) -> Vec<GameObjectRef> {
        self.overlap_sphere_all(object.get_position(), radius)
    }

    fn overlap_sphere_all(&self, position: Vector3, radius: f32) -> Vec<GameObjectRef>;

    /// Unity 의 `Physics.RaycastAll` 처럼, `origin` 에서 `direction` 으로 `max_distance` 만큼 뻗은
    /// 두께 없는 ray 에 닿는 오브젝트를 모두 돌려준다. 원형 collider 를 그 반지름의 구로 보고
    /// 높이까지 3차원으로 판정한다. ray 가 안에서 시작하는 collider 는 넣지 않는다.
    ///
    /// Unity 와 달리 결과는 `RaycastHit::distance` 가 가까운 것부터 정렬되어 있다.
    fn raycast_all(
        &self,
        origin: Vector3,
        direction: Vector3,
        max_distance: f32,
    ) -> Vec<RaycastHit>;
    fn overlap_box_all(&self, center: Vector3, size: Vector3) -> Vec<GameObjectRef>;
    fn raycast(
        &self,
        object: &GameObject,
        direction: Vector3,
        distance: f32,
    ) -> Option<GameObjectRef>;
}
