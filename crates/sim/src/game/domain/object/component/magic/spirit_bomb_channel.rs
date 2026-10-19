//! Port of `J/game/domain/object/component/magic/SpiritBombChannel.java`.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use super::{can_attack, java_round};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::projection::create_projection_targets;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use crate::game::util::raycast_hit::RaycastHit;

pub struct SpiritBombChannel {
    base: ComponentBase,
    direction: Vector3,
    beam_length: f32,
    total_damage: i32,
    elapsed: Cell<f32>,
    ticks_applied: Cell<i32>,
}

impl SpiritBombChannel {
    pub const CHARGE_DURATION: f32 = 0.4;
    pub const BEAM_DURATION: f32 = 4.0;
    pub const TICK_INTERVAL: f32 = 1.0;
    pub const BEAM_PROJECTILE: &'static str = "SpiritBombBeam";
    const TICK_COUNT: i32 = 4;
    const VISUAL_TICK_DURATION: f32 = 1.05;

    /// 빔이 보이는 굵기를 피해량으로 정하는 구간. 이 마법의 피해량은 흡수한 아군 체력의
    /// DAMAGE_FRACTION 배라 시전마다 다르고, 몇 마리를 얼마나 빨았느냐에 따라 백 단위에서
    /// 천 단위까지 벌어진다. 그래서 굵기를 피해량에 그대로 비례시키지 않고 이 구간 안에서만 늘린다 —
    /// 작은 한 방도 눈에 보이고, 큰 한 방도 화면을 덮지 않는다.
    ///
    /// 보이는 굵기일 뿐이고 판정과는 무관하다. 판정은 두께 없는 ray 로 한다.
    const MIN_WIDTH_DAMAGE: i32 = 100;
    const MAX_WIDTH_DAMAGE: i32 = 1000;
    const MIN_VISUAL_WIDTH: f32 = 0.25;
    const MAX_VISUAL_WIDTH: f32 = 1.0;

    /// 클릭한 위치는 방향만 정한다. 빔은 클릭 거리와 상관없이 `beam_length`(마법 사거리)만큼 뻗는다.
    /// 높이도 방향에 들어간다. 비행 유닛을 찍으면 client 가 그 유닛의 높이를 실어 보내므로 빔이 위로 간다.
    pub fn new(
        player: &GameObject,
        target_position: Vector3,
        total_damage: i32,
        beam_length: f32,
    ) -> Rc<Self> {
        let origin = player.get_position();
        let offset = target_position.subtract(origin);
        Rc::new(Self {
            base: ComponentBase::new(player),
            direction: offset.normalize(),
            beam_length,
            total_damage,
            elapsed: Cell::new(0.0),
            ticks_applied: Cell::new(0),
        })
    }

    fn apply_tick(&self, tick_index: i32) {
        let mut hit_targets: Vec<GameObjectRef> = Vec::new();
        let Some(first_hit) = self.find_closest_hit(&hit_targets) else {
            self.send_beam(self.beam_length);
            return;
        };

        let base_damage = self.total_damage / Self::TICK_COUNT;
        let remainder = self.total_damage % Self::TICK_COUNT;
        let mut remaining = base_damage + if tick_index < remainder { 1 } else { 0 };

        if remaining == 0 {
            self.send_beam(first_hit.distance);
            return;
        }

        // 대상이 죽으면 남은 피해를 같은 tick 안에서 ray 위 다음으로 가까운 적에게 넘긴다.
        let game_object = self.game_object();
        let mut hit = Some(first_hit);
        while let Some(current) = hit {
            if remaining <= 0 {
                break;
            }
            let target = current.game_object;
            hit_targets.push(target.clone());
            self.send_beam(current.distance);

            let mob = target.get_component::<dyn Mob>();
            let hp_before = mob.as_ref().map_or(0, |mob| mob.get_hp());

            let attack_info = AttackInfo::with_elements(
                remaining,
                BTreeSet::from([ElementType::Lightning, ElementType::Nature]),
            )
            .with_attacker(&game_object);
            for damageable in target.get_components::<dyn Damageable>() {
                damageable.on_damaged(attack_info.clone());
            }

            // Mob 이 없으면 잃은 체력을 알 수 없다. 면역이나 interceptor 로 체력이 안 깎여도 마찬가지라
            // 여기서 멈춘다. 그래야 같은 tick 안에서 루프가 돌지 않는다.
            let Some(mob) = mob else {
                return;
            };
            let hp_after = mob.get_hp();
            let hp_lost = hp_before - hp_after;
            let killed = hp_after <= 0 || target.is_dying() || target.is_destroyed();
            if hp_lost <= 0 || !killed {
                return;
            }

            // 속성 배율을 거친 뒤라 잃은 체력과 피해량이 다르다. 넘치는 체력의 비율만큼 피해를 남긴다.
            let overkill_hp = 0.max(-hp_after);
            remaining = java_round(remaining as f32 * overkill_hp as f32 / hp_lost as f32);
            hit = self.find_closest_hit(&hit_targets);
        }
    }

    /// 빔은 조준선을 벗어나지 않는다. 맞은 적의 중심으로 꺾지 않고, ray 가 그 적의 몸에 닿은 거리에서
    /// 끝낸다.
    fn send_beam(&self, length: f32) {
        let game_object = self.game_object();
        let end = game_object
            .get_position()
            .plus(self.direction.multiply(length));
        create_projection_targets(
            &self.game_context(),
            ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: game_object.get_id(),
            }),
            ProjectileTarget::Position(PositionProjectileTarget::from_position(end)),
            Self::BEAM_PROJECTILE,
            Self::VISUAL_TICK_DURATION,
            self.visual_width_of_this_bomb(),
        );
    }

    /// 이 한 방의 피해량을 보이는 굵기로 바꾼다. 구간 밖은 양 끝 값으로 자른다.
    pub(crate) fn visual_width(total_damage: i32) -> f32 {
        if total_damage <= Self::MIN_WIDTH_DAMAGE {
            return Self::MIN_VISUAL_WIDTH;
        }
        if total_damage >= Self::MAX_WIDTH_DAMAGE {
            return Self::MAX_VISUAL_WIDTH;
        }
        let progress = (total_damage - Self::MIN_WIDTH_DAMAGE) as f32
            / (Self::MAX_WIDTH_DAMAGE - Self::MIN_WIDTH_DAMAGE) as f32;
        Self::MIN_VISUAL_WIDTH + progress * (Self::MAX_VISUAL_WIDTH - Self::MIN_VISUAL_WIDTH)
    }

    fn visual_width_of_this_bomb(&self) -> f32 {
        Self::visual_width(self.total_damage)
    }

    fn find_closest_hit(&self, excluded: &[GameObjectRef]) -> Option<RaycastHit> {
        let game_object = self.game_object();
        self.game_context()
            .raycast_all(game_object.get_position(), self.direction, self.beam_length)
            .into_iter()
            .filter(|hit| !excluded.iter().any(|e| Rc::ptr_eq(e, &hit.game_object)))
            .filter(|hit| can_attack(&game_object, &hit.game_object))
            .find(|hit| hit.game_object.has_component::<dyn Damageable>())
    }
}

impl Component for SpiritBombChannel {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        if self.elapsed.get() < Self::CHARGE_DURATION || self.direction == Vector3::ZERO {
            return;
        }

        let due_ticks = Self::TICK_COUNT.min(
            ((self.elapsed.get() - Self::CHARGE_DURATION) / Self::TICK_INTERVAL).floor() as i32 + 1,
        );
        while self.ticks_applied.get() < due_ticks {
            self.apply_tick(self.ticks_applied.get());
            self.ticks_applied.set(self.ticks_applied.get() + 1);
        }

        if self.ticks_applied.get() == Self::TICK_COUNT {
            self.game_object().remove_component(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::context;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/SpiritBombChannelTest.java

    fn object(
        context: &GameContext,
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> GameObjectRef {
        let object = GameObject::new(master, prefab_type, position, context);
        object.set_status(Status::Idle);
        object
    }

    fn add_mob(object: &GameObjectRef) -> Rc<DummyMob> {
        let mob = DummyMob::new(object, 100);
        object.add_component_immediately(mob.clone());
        object.add_collider(CircleCollider::new(object, 0.5, false));
        mob
    }

    fn world(context: &GameContext, objects: &[&GameObjectRef]) {
        for object in objects {
            context
                .get_game_session_data()
                .push_game_object((*object).clone());
        }
    }

    fn channel_context() -> Rc<GameContext> {
        let context = context();
        context.set_delta_time(SpiritBombChannel::CHARGE_DURATION);
        context
    }

    fn player(context: &GameContext) -> GameObjectRef {
        object(
            context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        )
    }

    fn enemy(context: &GameContext, position: Vector3) -> (GameObjectRef, Rc<DummyMob>) {
        let enemy = object(context, Master::RightPlayer, PrefabType::MiniRock, position);
        let mob = add_mob(&enemy);
        (enemy, mob)
    }

    /// The beam end of every projection sent from `player`, in order.
    fn beam_ends(context: &GameContext, player: &GameObject, width: f32) -> Vec<Vector3> {
        context
            .drain_events::<ProjectileDto>()
            .into_iter()
            .map(|projectile| {
                assert_eq!(projectile.r#type, SpiritBombChannel::BEAM_PROJECTILE);
                assert_eq!(
                    projectile.start,
                    ProjectileTarget::Reference(ReferenceProjectileTarget {
                        id: player.get_id()
                    })
                );
                assert_eq!(projectile.duration, 1.05);
                assert_eq!(projectile.width, width);
                let ProjectileTarget::Position(end) = projectile.end else {
                    panic!("the beam ends at a position on the aim line");
                };
                Vector3::new(end.x, end.y, end.z)
            })
            .collect()
    }

    fn assert_beam_end(end: Vector3, x: f32, y: f32) {
        assert!((end.x - x).abs() < 1e-4, "beam end x {} != {x}", end.x);
        assert!((end.y - y).abs() < 1e-4, "beam end y {} != {y}", end.y);
        assert_eq!(end.z, 0.0);
    }

    #[test]
    fn damages_closest_enemy_on_beam_and_preserves_exact_four_tick_total() {
        let context = channel_context();
        let player = player(&context);
        let (near_enemy, near_mob) = enemy(&context, Vector3::new(2.0, 0.0, 0.0));
        let (far_enemy, far_mob) = enemy(&context, Vector3::new(4.0, 0.0, 0.0));
        world(&context, &[&player, &far_enemy, &near_enemy]);
        let channel = SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 7, 18.0);
        player.add_component_immediately(channel.clone());

        channel.update();
        context.set_delta_time(SpiritBombChannel::TICK_INTERVAL);
        channel.update();
        channel.update();
        channel.update();

        assert_eq!(near_mob.get_hp(), 93);
        assert_eq!(far_mob.get_hp(), 100);
        player.flush_components();
        assert!(!player.has_component::<SpiritBombChannel>());
        // 피해량 7 은 굵기 구간의 아래 끝이라 최소 굵기다.
        let ends = beam_ends(&context, &player, SpiritBombChannel::visual_width(7));
        assert_eq!(ends.len(), 4);
        for end in ends {
            assert_eq!(end, Vector3::new(1.5, 0.0, 0.0));
        }
    }

    #[test]
    fn a_small_hit_draws_the_thinnest_beam_and_a_huge_one_the_thickest() {
        assert_eq!(SpiritBombChannel::visual_width(0), 0.25);
        assert_eq!(SpiritBombChannel::visual_width(100), 0.25);
        assert_eq!(SpiritBombChannel::visual_width(1000), 1.0);
        assert_eq!(SpiritBombChannel::visual_width(5000), 1.0);
    }

    #[test]
    fn between_the_ends_the_beam_thickens_with_the_damage() {
        let half = SpiritBombChannel::visual_width(550);
        assert_eq!(half, 0.625);
        assert!(SpiritBombChannel::visual_width(300) < half);
        assert!(SpiritBombChannel::visual_width(800) > half);
    }

    #[test]
    fn beam_reaches_cast_range_even_when_clicked_close_to_the_player() {
        let context = channel_context();
        let player = player(&context);
        let (enemy, mob) = enemy(&context, Vector3::new(12.0, 0.0, 0.0));
        world(&context, &[&player, &enemy]);

        SpiritBombChannel::new(&player, Vector3::new(1.0, 0.0, 0.0), 40, 18.0).update();

        assert_eq!(mob.get_hp(), 90);
    }

    #[test]
    fn enemy_outside_the_lane_is_not_hit() {
        let context = channel_context();
        let player = player(&context);
        let (off_lane, off_lane_mob) = enemy(&context, Vector3::new(5.0, 0.0, 3.0));
        let (beyond_range, beyond_range_mob) = enemy(&context, Vector3::new(25.0, 0.0, 0.0));
        world(&context, &[&player, &off_lane, &beyond_range]);

        SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 40, 18.0).update();

        assert_eq!(off_lane_mob.get_hp(), 100);
        assert_eq!(beyond_range_mob.get_hp(), 100);
    }

    #[test]
    fn overkill_carries_over_to_the_next_enemy_in_the_same_tick() {
        let context = channel_context();
        let player = player(&context);
        let (first, first_mob) = enemy(&context, Vector3::new(3.0, 0.0, 0.0));
        first_mob.apply_damage(AttackInfo::new(70, ElementType::None));
        let (second, second_mob) = enemy(&context, Vector3::new(6.0, 0.0, 0.0));
        world(&context, &[&player, &second, &first]);

        // 첫 tick 피해량 40: 첫 적은 30 만 남아 있어 10 이 넘치고, 그 10 이 다음 적에게 간다.
        SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 160, 18.0).update();

        assert!(first_mob.get_hp() <= 0);
        assert_eq!(second_mob.get_hp(), 90);
        let ends = beam_ends(&context, &player, SpiritBombChannel::visual_width(160));
        assert_eq!(ends.len(), 2);
        assert_beam_end(ends[0], 2.5, 0.0);
        assert_beam_end(ends[1], 5.5, 0.0);
    }

    #[test]
    fn beam_stays_on_the_aim_line_and_stops_beside_an_off_center_enemy() {
        let context = channel_context();
        let player = player(&context);
        let (enemy, mob) = enemy(&context, Vector3::new(5.0, 0.0, 0.3));
        world(&context, &[&player, &enemy]);

        SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 40, 18.0).update();

        // 적의 중심 (5, 0, 0.3) 로 꺾지 않고, 조준선이 반지름 0.5 인 몸에 처음 닿는 (4.6, 0, 0) 에서 끝난다.
        assert_eq!(mob.get_hp(), 90);
        let ends = beam_ends(&context, &player, SpiritBombChannel::visual_width(40));
        assert_eq!(ends.len(), 1);
        assert_beam_end(ends[0], 4.6, 0.0);
    }

    #[test]
    fn beam_reaches_cast_range_when_nothing_is_on_the_line() {
        let context = channel_context();
        let player = player(&context);
        world(&context, &[&player]);

        SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 40, 18.0).update();

        let ends = beam_ends(&context, &player, SpiritBombChannel::visual_width(40));
        assert_eq!(ends.len(), 1);
        assert_beam_end(ends[0], 18.0, 0.0);
    }

    #[test]
    fn enemy_just_behind_the_caster_is_not_hit() {
        let context = channel_context();
        let player = player(&context);
        let (behind, behind_mob) = enemy(&context, Vector3::new(-0.5, 0.0, 0.0));
        let (ahead, ahead_mob) = enemy(&context, Vector3::new(8.0, 0.0, 0.0));
        world(&context, &[&player, &behind, &ahead]);

        SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 40, 18.0).update();

        assert_eq!(behind_mob.get_hp(), 100);
        assert_eq!(ahead_mob.get_hp(), 90);
    }

    #[test]
    fn clicking_a_flying_enemy_aims_the_beam_up_at_it() {
        let context = channel_context();
        let player = player(&context);
        let (flying, flying_mob) = enemy(&context, Vector3::new(6.0, 3.0, 0.0));
        let (grounded, grounded_mob) = enemy(&context, Vector3::new(3.0, 0.0, 0.0));
        world(&context, &[&player, &grounded, &flying]);

        // client 는 찍은 비행 유닛의 높이까지 실어 보낸다.
        SpiritBombChannel::new(&player, Vector3::new(6.0, 3.0, 0.0), 40, 18.0).update();

        assert_eq!(flying_mob.get_hp(), 90);
        assert_eq!(grounded_mob.get_hp(), 100);
        // ray 는 (6, 3, 0) 쪽으로 위를 향하고, 반지름 0.5 인 몸에 거리 sqrt(45) - 0.5 에서 닿는다.
        let length = (45.0f64).sqrt() as f32;
        let hit_distance = length - 0.5;
        let ends = beam_ends(&context, &player, SpiritBombChannel::visual_width(40));
        assert_eq!(ends.len(), 1);
        assert_beam_end(
            ends[0],
            6.0 / length * hit_distance,
            3.0 / length * hit_distance,
        );
    }
}
