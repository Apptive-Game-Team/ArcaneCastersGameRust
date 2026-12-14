//! Port of `J/game/domain/magic/implement/shoot/SpiritBombMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::magic::java_round;
use crate::game::domain::object::component::magic::shot::DEFAULT_SHOT_RANGE;
use crate::game::domain::object::component::magic::spirit_bomb_channel::SpiritBombChannel;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Drains every allied summon down to half hp and fires the drained hp, times 0.7, as a channelled
/// beam from the caster toward the aim.
#[derive(Debug, Default)]
pub struct SpiritBombMagic;

impl SpiritBombMagic {
    pub const ALLY_HP_FLOOR_FRACTION: f32 = 0.5;
    pub const DAMAGE_FRACTION: f32 = 0.7;
    pub const ABSORB_PROJECTILE_DURATION: f32 = 0.35;
    pub const ABSORB_PROJECTILE: &'static str = "ElectricAbsorb";
}

impl Magic for SpiritBombMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.run_with_origin(game_context, master, Some(position), position);
    }

    fn run_with_origin(
        &self,
        game_context: &GameContext,
        master: Master,
        _cast_origin: Option<Vector3>,
        position: Vector3,
    ) {
        let Some(player) = game_context.find_player_game_object(master) else {
            return;
        };

        let direction = position.subtract(player.get_position());
        if direction == Vector3::ZERO {
            return;
        }

        let mut absorbed_hp = 0;
        for ally in game_context.get_active_game_objects() {
            if std::rc::Rc::ptr_eq(&ally, &player)
                || ally.get_master() != master
                || ally.get_type() == PrefabType::Player
            {
                continue;
            }

            let Some(mob) = ally.get_component::<dyn Mob>() else {
                continue;
            };
            let drained_hp = mob.drain_hp_above_fraction(Self::ALLY_HP_FLOOR_FRACTION);
            if drained_hp == 0 {
                continue;
            }

            absorbed_hp += drained_hp;
            projection::create_projection(
                game_context,
                &ally,
                &player,
                Self::ABSORB_PROJECTILE,
                Self::ABSORB_PROJECTILE_DURATION,
            );
        }

        let total_damage = java_round(absorbed_hp as f32 * Self::DAMAGE_FRACTION);
        // 클릭은 방향만 정한다. 빔은 클릭 거리와 상관없이 마법 사거리 끝까지 뻗는다.
        let beam_length = game_context.get_parameters().get_value_or_default(
            GameObjectKey::SpiritBomb,
            ParameterKey::Range,
            DEFAULT_SHOT_RANGE,
        ) as f32;
        player.add_component(SpiritBombChannel::new(
            &player,
            position,
            total_damage,
            beam_length,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::magic::spirit_bomb_channel::SpiritBombChannel;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::dto::Status;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;

    #[test]
    fn drains_only_health_above_half_and_starts_channel_with_absorbed_damage() {
        let context = context_with_parameters(&[("spirit_bomb", "range", 18.0)]);
        let player = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        let healthy_ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 0.0),
        );
        let healthy_mob = DummyMob::new(&healthy_ally, 100);
        healthy_ally.add_component_immediately(healthy_mob.clone());
        healthy_mob.apply_damage(AttackInfo::new(20, ElementType::None));

        let low_ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 1.0),
        );
        let low_mob = DummyMob::new(&low_ally, 100);
        low_ally.add_component_immediately(low_mob.clone());
        low_mob.apply_damage(AttackInfo::new(60, ElementType::None));

        for object in [&player, &healthy_ally, &low_ally] {
            object.set_status(Status::Idle);
            context
                .get_game_session_data()
                .push_game_object(object.clone());
        }

        SpiritBombMagic.run_with_origin(
            &context,
            Master::LeftPlayer,
            Some(Vector3::ZERO),
            Vector3::new(6.0, 0.0, 0.0),
        );

        assert_eq!(healthy_mob.get_hp(), 50);
        assert_eq!(low_mob.get_hp(), 40);
        assert_eq!(
            player.get_components_to_add_of::<SpiritBombChannel>().len(),
            1
        );

        let projections = context.drain_events::<ProjectileDto>();
        assert_eq!(projections.len(), 1);
        assert_eq!(projections[0].r#type, SpiritBombMagic::ABSORB_PROJECTILE);
        assert_eq!(
            projections[0].duration,
            SpiritBombMagic::ABSORB_PROJECTILE_DURATION
        );
        let ProjectileTarget::Reference(start) = &projections[0].start else {
            panic!("the projection starts at the ally object");
        };
        let ProjectileTarget::Reference(end) = &projections[0].end else {
            panic!("the projection ends at the player object");
        };
        assert_eq!(start.id, healthy_ally.get_id());
        assert_eq!(end.id, player.get_id());
    }
}
