//! Port of `J/game/service/CastPlacement.java`.
//!
//! 유닛과 건물을 놓을 자리가 이미 땅 위의 다른 몸과 겹치거나 물 위인지 본다. 공중에 나타나는 소환은
//! 무엇과도 겹쳐 놓을 수 있고, 공중에 떠 있는 몸도 장애물로 치지 않는다. 쏘기·떨구기·폭발처럼 몸을
//! 남기지 않는 마법은 검사하지 않는다.

use super::game_context::GameContext;
use super::magic_input_handler::{MAP_MAX_X, MAP_MAX_Z, MAP_MIN_X, MAP_MIN_Z};
use crate::game::config::game_config::AERIAL_STANDARD_HEIGHT;
use crate::game::domain::magic::magic::BoundMagic;
use crate::game::domain::map::terrain::Terrain;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;

const PREFAB_BEAN_SUFFIX: &str = "_prefab";
const RADIUS_PARAMETER: &str = "radius";
const DEFAULT_BODY_RADIUS: f32 = 0.3;

// 두 몸의 반경 합에 이 비율을 곱한 거리보다 가까워야 겹친 것으로 본다. Unity client 가 같은 값을 쓴다.
pub const PLACEMENT_OVERLAP_RATIO: f32 = 0.6;
// 막힌 자리 둘레를 SNAP_RING_STEP 간격으로 SNAP_RING_COUNT 겹, 겹마다 SNAP_DIRECTIONS 방향을 본다.
pub const SNAP_RING_STEP: f32 = 0.25;
pub const SNAP_RING_COUNT: i32 = 12;
pub const SNAP_DIRECTIONS: i32 = 16;

pub fn is_blocked(game_context: &GameContext, magic: &BoundMagic, position: Vector3) -> bool {
    let Some(summoning) = magic.as_object_summoning() else {
        return false;
    };
    if summoning.summons_airborne(game_context.get_parameters()) {
        return false;
    }

    let radius = body_radius(game_context, summoning.summoned_prefab());
    let ground = position.grounded();
    if touches_water(game_context.get_terrain(), ground, radius) {
        return true;
    }
    game_context
        .get_active_game_objects()
        .iter()
        .any(|other| overlaps_ground_body(other, ground, radius))
}

/// 겨눈 자리가 막혔으면 사거리와 맵 안에서 가장 가까운 빈자리를 찾는다. 링은 안쪽부터, 각 링은 +x 방향
/// (각도 0)에서 시작해 반시계로 돌며, 처음 찾은 빈자리를 돌려준다. 없으면 비어 있다.
pub fn resolve_spot(
    game_context: &GameContext,
    magic: &BoundMagic,
    aim: Vector3,
    origin: Vector3,
    range: f64,
) -> Option<Vector3> {
    if !is_blocked(game_context, magic, aim) {
        return Some(aim);
    }

    for ring in 1..=SNAP_RING_COUNT {
        let distance = ring as f32 * SNAP_RING_STEP;
        for i in 0..SNAP_DIRECTIONS {
            let angle = std::f64::consts::PI * 2.0 * i as f64 / SNAP_DIRECTIONS as f64;
            let candidate = aim.plus_xyz(
                (angle.cos() * distance as f64) as f32,
                0.0,
                (angle.sin() * distance as f64) as f32,
            );
            if !inside_map(candidate) || origin.distance(candidate) > range {
                continue;
            }
            if !is_blocked(game_context, magic, candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

// 겨눈 자리에서 물 칸의 1 x 1 사각형까지 가장 가까운 점의 거리가 소환 반경 * 비율보다 작으면 막힌다.
// 사각형 안을 겨누면 거리가 0 이라 막힌다. 다리 칸은 물이 아니므로 막지 않는다. Unity client 가 같은 식을 쓴다.
fn touches_water(terrain: &Terrain, ground: Vector3, radius: f32) -> bool {
    if terrain.is_empty() {
        return false;
    }
    terrain.distance_to_water(ground) < (radius * PLACEMENT_OVERLAP_RATIO) as f64
}

fn overlaps_ground_body(other: &GameObject, ground: Vector3, radius: f32) -> bool {
    if !other.is_active() || other.is_destroyed() {
        return false;
    }
    if other.get_position().get_y() >= AERIAL_STANDARD_HEIGHT {
        return false;
    }
    if !other.has_component::<dyn Damageable>() {
        return false;
    }

    let Some(body_radius) = other
        .first_body_collider()
        .and_then(|collider| collider.horizontal_radius())
    else {
        return false;
    };

    let distance = other.get_position().grounded().distance(ground);
    distance < ((body_radius + radius) * PLACEMENT_OVERLAP_RATIO) as f64
}

fn body_radius(game_context: &GameContext, prefab_type: PrefabType) -> f32 {
    let bean_name = prefab_type.get_bean_name();
    let object_name = bean_name
        .strip_suffix(PREFAB_BEAN_SUFFIX)
        .unwrap_or(bean_name);
    game_context.get_parameters().get_value_or_default(
        object_name,
        RADIUS_PARAMETER,
        DEFAULT_BODY_RADIUS as f64,
    ) as f32
}

fn inside_map(position: Vector3) -> bool {
    position.get_x() >= MAP_MIN_X
        && position.get_x() <= MAP_MAX_X
        && position.get_z() >= MAP_MIN_Z
        && position.get_z() <= MAP_MAX_Z
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Stub magics and bodies for the placement and input tests. The Java tests mock `Magic`
    //! with the `ObjectSummoningMagic` interface; these stand in for that.

    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::magic::magic::Magic;
    use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::{Component, ComponentBase};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::dto::Master;

    pub struct SummoningStub {
        pub airborne: bool,
    }

    impl Magic for SummoningStub {
        fn run(&self, _: &GameContext, _: Master, _: Vector3) {}

        fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
            Some(self)
        }
    }

    impl ObjectSummoningMagic for SummoningStub {
        fn summoned_prefab(&self) -> PrefabType {
            PrefabType::GroundTower
        }

        fn summons_airborne(&self, _: &crate::game::domain::parameters::Parameters) -> bool {
            self.airborne
        }
    }

    pub struct NoBodyStub;

    impl Magic for NoBodyStub {
        fn run(&self, _: &GameContext, _: Master, _: Vector3) {}
    }

    pub fn summoning(airborne: bool) -> BoundMagic {
        BoundMagic::new(
            1,
            "tower",
            ElementType::None,
            Arc::new(SummoningStub { airborne }),
        )
    }

    pub fn no_body() -> BoundMagic {
        BoundMagic::new(2, "shot", ElementType::None, Arc::new(NoBodyStub))
    }

    pub struct DamageableStub {
        base: ComponentBase,
    }

    impl Damageable for DamageableStub {
        fn on_damaged(&self, _attack_info: AttackInfo) {}
        fn on_damaged_with_delay(&self, _attack_info: AttackInfo, _delay: f32) {}
    }

    impl Component for DamageableStub {
        fn base(&self) -> &ComponentBase {
            &self.base
        }
        crate::component_interfaces!(Damageable);
    }

    /// An active ground body with a damageable component and a solid circle collider.
    pub fn body(context: &GameContext, position: Vector3, radius: f32) -> GameObjectRef {
        let object = context.spawn(Master::None, PrefabType::RockGolem, position);
        object.add_collider(CircleCollider::new(&object, radius, false));
        object.add_component_immediately(Rc::new(DamageableStub {
            base: ComponentBase::new(&object),
        }));
        context
            .get_game_session_data()
            .push_game_object(object.clone());
        object
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use super::test_support::*;
    use super::*;
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};

    fn context(radius: f64) -> Rc<GameContext> {
        let source = MapParameterSource::new().with("ground_tower", "radius", radius);
        GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::new()),
        )
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }

    // ---- CastPlacementTest ----

    #[test]
    fn overlap_threshold_is_the_radius_sum_times_the_overlap_ratio() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 0.0, 5.0), 0.5);
        let tower = summoning(false);
        let sum = 1.5f32; // 타워 반경 1 + 몸 반경 0.5

        assert_eq!(PLACEMENT_OVERLAP_RATIO, 0.6);
        assert!(!is_blocked(
            &context,
            &tower,
            Vector3::new(5.0 + 0.7 * sum, 0.0, 5.0)
        ));
        assert!(is_blocked(
            &context,
            &tower,
            Vector3::new(5.0 + 0.5 * sum, 0.0, 5.0)
        ));
    }

    #[test]
    fn airborne_bodies_neither_block_nor_are_blocked() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 3.0, 5.0), 0.5);
        assert!(!is_blocked(
            &context,
            &summoning(false),
            Vector3::new(5.0, 0.0, 5.0)
        ));

        let crowded = self::context(1.0);
        body(&crowded, Vector3::new(5.0, 0.0, 5.0), 0.5);
        assert!(!is_blocked(
            &crowded,
            &summoning(true),
            Vector3::new(5.0, 0.0, 5.0)
        ));
    }

    #[test]
    fn magics_that_leave_no_body_are_never_blocked() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 0.0, 5.0), 0.5);
        assert!(!is_blocked(
            &context,
            &no_body(),
            Vector3::new(5.0, 0.0, 5.0)
        ));
    }

    #[test]
    fn free_aim_point_is_returned_unchanged() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 0.0, 5.0), 0.5);
        let aim = Vector3::new(9.0, 0.0, 5.0);

        let spot = resolve_spot(
            &context,
            &summoning(false),
            aim,
            Vector3::new(1.0, 0.0, 5.0),
            20.0,
        );

        assert_eq!(spot, Some(aim));
    }

    #[test]
    fn blocked_aim_snaps_to_the_first_free_direction_of_the_innermost_free_ring() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 0.0, 5.0), 0.5);

        let spot = resolve_spot(
            &context,
            &summoning(false),
            Vector3::new(5.0, 0.0, 5.0),
            Vector3::new(1.0, 0.0, 5.0),
            9.0,
        )
        .unwrap();

        // 임계값 0.9 이므로 링 1~3 (0.25~0.75)은 막히고, 링 4 (1.0)의 각도 0 (+x)이 처음 빈자리다
        assert_close(spot.get_x(), 6.0);
        assert_close(spot.get_z(), 5.0);
    }

    #[test]
    fn directions_are_tried_in_order_skipping_candidates_outside_the_map() {
        let context = context(1.0);
        body(&context, Vector3::new(18.0, 0.0, 5.0), 0.5);

        let spot = resolve_spot(
            &context,
            &summoning(false),
            Vector3::new(18.0, 0.0, 5.0),
            Vector3::new(15.0, 0.0, 5.0),
            9.0,
        )
        .unwrap();

        // 링 4 에서 각도 0~3 은 x > 18 이라 맵 밖이고, 각도 90도 (+z)가 처음 맵 안의 빈자리다
        assert_close(spot.get_x(), 18.0);
        assert_close(spot.get_z(), 6.0);
    }

    #[test]
    fn candidates_beyond_the_range_are_skipped() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 0.0, 5.0), 0.5);
        let tower = summoning(false);
        let aim = Vector3::new(5.0, 0.0, 5.0);

        assert!(resolve_spot(&context, &tower, aim, aim, 0.9).is_none());
        assert!(resolve_spot(&context, &tower, aim, aim, 1.05).is_some());
    }

    #[test]
    fn empty_when_everything_within_range_is_blocked() {
        let context = context(1.0);
        body(&context, Vector3::new(5.0, 0.0, 5.0), 5.0);
        let aim = Vector3::new(5.0, 0.0, 5.0);

        // 임계값 (5 + 1) * 0.6 = 3.6 이 탐색 반경 최대 3.0 보다 크다
        assert!(resolve_spot(&context, &summoning(false), aim, aim, 3.0).is_none());
    }

    // ---- CastPlacementWaterTest ----

    // 땅 위 소환 prefab(GroundTower)의 반경 1 이면 물에서 0.6 안쪽이 막힌다
    const RADIUS: f32 = 1.0;
    const THRESHOLD: f32 = RADIUS * PLACEMENT_OVERLAP_RATIO;

    fn river() -> Rc<GameContext> {
        let context = context(RADIUS as f64);
        context.set_terrain(Terrain::river_layout());
        context
    }

    #[test]
    fn aim_inside_a_water_cell_blocks_a_ground_summon() {
        let context = river();
        assert!(is_blocked(
            &context,
            &summoning(false),
            Vector3::new(9.0, 0.0, 5.0)
        ));
        assert!(is_blocked(
            &context,
            &summoning(false),
            Vector3::new(8.5, 0.0, 0.5)
        ));
    }

    #[test]
    fn the_block_edge_is_the_nearest_point_of_the_square_at_the_overlap_threshold() {
        let context = river();
        let tower = summoning(false);

        // 왼쪽 은행에서 물 칸의 왼쪽 변 x = 8 까지의 거리
        assert!(is_blocked(
            &context,
            &tower,
            Vector3::new(8.0 - THRESHOLD + 0.01, 0.0, 5.0)
        ));
        assert!(!is_blocked(
            &context,
            &tower,
            Vector3::new(8.0 - THRESHOLD - 0.01, 0.0, 5.0)
        ));
        // 모서리는 변이 아니라 점까지 잰다: (7.6, 3.6)에서 칸 (8, 4)의 모서리 (8, 4)까지 약 0.566
        assert!(is_blocked(&context, &tower, Vector3::new(7.6, 0.0, 3.6)));
        assert!(!is_blocked(&context, &tower, Vector3::new(7.3, 0.0, 3.3)));
    }

    #[test]
    fn a_bridge_cell_is_not_blocked() {
        let context = river();
        // 다리 한가운데는 가장 가까운 물 칸까지 1.5, 임계값 0.6 보다 멀다
        assert!(!is_blocked(
            &context,
            &summoning(false),
            Vector3::new(8.5, 0.0, 2.5)
        ));
        assert!(!is_blocked(
            &context,
            &summoning(false),
            Vector3::new(9.5, 0.0, 7.5)
        ));
    }

    #[test]
    fn an_airborne_summon_and_a_magic_that_leaves_no_body_are_never_blocked_by_water() {
        let context = river();
        let in_the_water = Vector3::new(9.0, 0.0, 5.0);
        assert!(!is_blocked(&context, &summoning(true), in_the_water));
        assert!(!is_blocked(&context, &no_body(), in_the_water));
    }

    #[test]
    fn the_open_arena_never_blocks_on_water() {
        let context = context(RADIUS as f64);
        assert!(!is_blocked(
            &context,
            &summoning(false),
            Vector3::new(9.0, 0.0, 5.0)
        ));
    }

    #[test]
    fn resolve_spot_moves_a_ground_summon_out_of_the_water_to_a_free_spot() {
        let context = river();
        let tower = summoning(false);
        let aim = Vector3::new(9.0, 0.0, 5.0);

        let spot = resolve_spot(&context, &tower, aim, Vector3::new(1.0, 0.0, 5.0), 20.0).unwrap();

        assert_ne!(spot, aim);
        assert!(!is_blocked(&context, &tower, spot));
        assert!(!Terrain::river_layout().is_water_at(spot));
    }

    #[test]
    fn resolve_spot_keeps_a_free_aim_point_on_a_bridge() {
        let context = river();
        let aim = Vector3::new(8.5, 0.0, 2.5);
        assert_eq!(
            resolve_spot(
                &context,
                &summoning(false),
                aim,
                Vector3::new(1.0, 0.0, 5.0),
                20.0
            ),
            Some(aim)
        );
    }

    #[test]
    fn an_airborne_summon_aimed_at_the_water_is_kept_where_it_was_aimed() {
        let context = river();
        let aim = Vector3::new(9.0, 0.0, 5.0);
        assert_eq!(
            resolve_spot(
                &context,
                &summoning(true),
                aim,
                Vector3::new(1.0, 0.0, 5.0),
                20.0
            ),
            Some(aim)
        );
    }
}
