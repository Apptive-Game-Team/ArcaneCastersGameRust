//! Port of `J/game/domain/object/component/magic/SpiritBombChannel.java`.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use super::{can_attack, create_projection_between_objects};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;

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
    pub const BEAM_WIDTH: f32 = 0.75;
    pub const BEAM_PROJECTILE: &'static str = "SpiritBombBeam";
    const TICK_COUNT: i32 = 4;
    const VISUAL_TICK_DURATION: f32 = 1.05;

    /// 빔이 보이는 굵기를 피해량으로 정하는 구간. 이 마법의 피해량은 흡수한 아군 체력의
    /// DAMAGE_FRACTION 배라 시전마다 다르고, 몇 마리를 얼마나 빨았느냐에 따라 백 단위에서
    /// 천 단위까지 벌어진다. 그래서 굵기를 피해량에 그대로 비례시키지 않고 이 구간 안에서만 늘린다 —
    /// 작은 한 방도 눈에 보이고, 큰 한 방도 화면을 덮지 않는다.
    ///
    /// `BEAM_WIDTH` 와 다른 값이라는 점에 주의하라. 그쪽은 대상을 고르는 판정 폭이고
    /// 피해량과 무관하게 고정이다. 여기 값은 보이는 굵기일 뿐이라 둘은 일부러 갈라져 있다.
    const MIN_WIDTH_DAMAGE: i32 = 100;
    const MAX_WIDTH_DAMAGE: i32 = 1000;
    const MIN_VISUAL_WIDTH: f32 = 0.25;
    const MAX_VISUAL_WIDTH: f32 = 1.0;

    pub fn new(player: &GameObject, target_position: Vector3, total_damage: i32) -> Rc<Self> {
        let origin = player.get_position().grounded();
        let offset = target_position.grounded().subtract(origin);
        Rc::new(Self {
            base: ComponentBase::new(player),
            direction: offset.normalize(),
            beam_length: offset.distance(Vector3::ZERO) as f32,
            total_damage,
            elapsed: Cell::new(0.0),
            ticks_applied: Cell::new(0),
        })
    }

    fn apply_tick(&self, tick_index: i32) {
        let Some(target) = self.find_closest_target() else {
            return;
        };
        let base_damage = self.total_damage / Self::TICK_COUNT;
        let remainder = self.total_damage % Self::TICK_COUNT;
        let tick_damage = base_damage + if tick_index < remainder { 1 } else { 0 };
        let game_object = self.game_object();
        create_projection_between_objects(
            &self.game_context(),
            &game_object,
            &target,
            Self::BEAM_PROJECTILE,
            Self::VISUAL_TICK_DURATION,
            self.visual_width_of_this_bomb(),
        );
        if tick_damage == 0 {
            return;
        }
        let attack_info = AttackInfo::with_elements(
            tick_damage,
            BTreeSet::from([ElementType::Lightning, ElementType::Nature]),
        )
        .with_attacker(&game_object);
        for damageable in target.get_components::<dyn Damageable>() {
            damageable.on_damaged(attack_info.clone());
        }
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

    fn find_closest_target(&self) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        let origin = game_object.get_position().grounded();
        let end = origin.plus(self.direction.multiply(self.beam_length));
        self.game_context()
            .get_active_game_objects()
            .into_iter()
            .filter(|target| can_attack(&game_object, target))
            .filter(|target| target.has_component::<dyn Damageable>())
            .filter(|target| {
                let target_radius = target
                    .get_first_circle_collider()
                    .and_then(|collider| collider.as_circle().map(|circle| circle.get_radius()))
                    .unwrap_or(0.0);
                Self::distance_to_segment(target.get_position().grounded(), origin, end)
                    <= (Self::BEAM_WIDTH + target_radius) as f64
            })
            .min_by(|a, b| {
                a.get_position()
                    .distance(origin)
                    .total_cmp(&b.get_position().distance(origin))
            })
    }

    pub(crate) fn distance_to_segment(point: Vector3, start: Vector3, end: Vector3) -> f64 {
        let segment = end.subtract(start);
        let length_squared = segment.dot(segment);
        if length_squared == 0.0 {
            return point.distance(start);
        }
        let progress = (point.subtract(start).dot(segment) / length_squared).clamp(0.0, 1.0);
        let closest = start.plus(segment.multiply(progress));
        point.distance(closest)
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
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::context;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
    use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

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

    // J/.../component/magic/SpiritBombChannelTest.java
    #[test]
    fn damages_closest_enemy_on_beam_and_preserves_exact_four_tick_total() {
        let context = context();
        context.set_delta_time(SpiritBombChannel::CHARGE_DURATION);
        let player = object(
            &context,
            Master::LeftPlayer,
            PrefabType::GroundCannon,
            Vector3::ZERO,
        );
        let near_enemy = object(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(2.0, 0.0, 0.0),
        );
        let near_mob = add_mob(&near_enemy);
        let far_enemy = object(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(4.0, 0.0, 0.0),
        );
        let far_mob = add_mob(&far_enemy);
        context
            .get_game_session_data()
            .push_game_object(player.clone());
        context
            .get_game_session_data()
            .push_game_object(far_enemy.clone());
        context
            .get_game_session_data()
            .push_game_object(near_enemy.clone());
        let channel = SpiritBombChannel::new(&player, Vector3::new(6.0, 0.0, 0.0), 7);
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
        // 굵기까지 실어 보내는 overload 로 바뀌었다. 피해량 7 은 굵기 구간의 아래 끝이라 최소 굵기다.
        let projectiles = context.drain_events::<ProjectileDto>();
        assert_eq!(projectiles.len(), 4);
        for projectile in projectiles {
            assert_eq!(projectile.r#type, SpiritBombChannel::BEAM_PROJECTILE);
            assert_eq!(
                projectile.start,
                ProjectileTarget::Reference(ReferenceProjectileTarget {
                    id: player.get_id()
                })
            );
            assert_eq!(
                projectile.end,
                ProjectileTarget::Reference(ReferenceProjectileTarget {
                    id: near_enemy.get_id()
                })
            );
            assert_eq!(projectile.duration, 1.05);
            assert_eq!(projectile.width, SpiritBombChannel::visual_width(7));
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
}
