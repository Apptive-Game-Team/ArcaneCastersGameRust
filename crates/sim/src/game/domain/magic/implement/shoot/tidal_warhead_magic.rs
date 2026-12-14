//! Port of `J/game/domain/magic/implement/shoot/TidalWarheadMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::magic::shot::DEFAULT_SHOT_RANGE;
use crate::game::domain::object::component::magic::tidal_warhead_projectile::TidalWarheadProjectile;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Locks onto the enemy closest to the aim, air targets first, and sends a warhead after it.
#[derive(Debug, Default)]
pub struct TidalWarheadMagic;

impl Magic for TidalWarheadMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let Some(source) = game_context.find_player_game_object(master) else {
            return;
        };

        // Java falls back to the caster's position for a null aim; `Magic::run` never passes one
        let aim_position = position;
        let Some(target) = self.select_target(game_context, &source, aim_position) else {
            return;
        };

        let targets_air = (TargetMask::of(&target) & TargetMask::Air.bit()) != 0;
        let prefab_type = if targets_air {
            PrefabType::TidalWarhead
        } else {
            PrefabType::GroundTidalWarhead
        };

        let warhead = GameObject::new(master, prefab_type, source.get_position(), game_context);
        warhead
            .get_component::<TidalWarheadProjectile>()
            .expect("tidal warhead prefab has no TidalWarheadProjectile")
            .set_target(&target, targets_air);
    }
}

impl TidalWarheadMagic {
    pub fn select_target(
        &self,
        game_context: &GameContext,
        source: &GameObject,
        aim_position: Vector3,
    ) -> Option<GameObjectRef> {
        self.find_closest_target(game_context, source, aim_position, TargetMask::Air.bit())
            .or_else(|| {
                self.find_closest_target(
                    game_context,
                    source,
                    aim_position,
                    TargetMask::Ground.bit(),
                )
            })
    }

    pub fn find_closest_target(
        &self,
        game_context: &GameContext,
        source: &GameObject,
        aim_position: Vector3,
        target_mask: i32,
    ) -> Option<GameObjectRef> {
        let origin = source.get_position();
        let range = game_context.get_parameters().get_value_or_default(
            "tidal_warhead",
            "range",
            DEFAULT_SHOT_RANGE,
        );
        game_context
            .get_active_game_objects()
            .into_iter()
            .filter(|candidate| target_relation::can_attack(source, candidate))
            .filter(|candidate| origin.distance(candidate.get_position()) <= range)
            .filter(|candidate| !candidate.get_components::<dyn Damageable>().is_empty())
            .filter(|candidate| (TargetMask::of(candidate) & target_mask) != 0)
            .min_by(|a, b| {
                a.get_position()
                    .distance(aim_position)
                    .total_cmp(&b.get_position().distance(aim_position))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::dto::Status;
    use crate::game::service::game_context::GameContext;
    use std::rc::Rc;

    fn object(
        context: &GameContext,
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> GameObjectRef {
        let object = detached(context, master, prefab_type, position);
        object.set_status(Status::Idle);
        context
            .get_game_session_data()
            .push_game_object(object.clone());
        object
    }

    fn damageable(context: &GameContext, master: Master, position: Vector3) -> GameObjectRef {
        let object = object(context, master, PrefabType::MiniRock, position);
        object.add_component_immediately(DummyMob::new(&object, 100));
        object
    }

    #[test]
    fn skips_air_targets_beyond_the_card_range() {
        let ctx = context();
        let source = object(&ctx, Master::LeftPlayer, PrefabType::Player, Vector3::ZERO);
        let ground = damageable(&ctx, Master::RightPlayer, Vector3::new(18.0, 0.0, 0.0));
        let air = damageable(&ctx, Master::RightPlayer, Vector3::new(18.0, 2.0, 0.0));
        assert!(air.is_active() && ground.is_active());
        let selected = TidalWarheadMagic.select_target(&ctx, &source, air.get_position());
        assert!(Rc::ptr_eq(&selected.unwrap(), &ground));
    }

    #[test]
    fn prefers_aerial_target_even_when_ground_target_is_closer_to_aim() {
        let context = context();
        let source = object(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        let ground_enemy = damageable(&context, Master::RightPlayer, Vector3::new(1.0, 0.0, 0.0));
        let aerial_enemy = damageable(&context, Master::RightPlayer, Vector3::new(8.0, 3.0, 0.0));

        let target =
            TidalWarheadMagic.select_target(&context, &source, ground_enemy.get_position());

        assert!(Rc::ptr_eq(&target.expect("target"), &aerial_enemy));
    }

    #[test]
    fn falls_back_to_ground_target_when_no_aerial_enemy_exists() {
        let context = context();
        let source = object(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        let near_ground_enemy =
            damageable(&context, Master::RightPlayer, Vector3::new(2.0, 0.0, 0.0));
        let _far_ground_enemy =
            damageable(&context, Master::RightPlayer, Vector3::new(6.0, 0.0, 0.0));

        let target = TidalWarheadMagic.select_target(&context, &source, Vector3::ZERO);

        assert!(Rc::ptr_eq(&target.expect("target"), &near_ground_enemy));
    }
}
