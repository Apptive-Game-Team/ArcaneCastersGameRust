//! Port of `J/game/domain/bot/ThreatAssessment.java`.

use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::enemy_threat::EnemyThreat;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

/// Beyond this distance an enemy no longer contributes to defensive pressure.
pub const PRESSURE_HORIZON: f64 = 9.0;

/// Weighted threat count at which pressure is considered maximal.
pub const PRESSURE_SATURATION: f64 = 3.0;

/// What the bot knows about hostile objects on the field this tick: which ones can still be hit,
/// how much pressure they put on the position the bot defends, and which lane that pressure sits
/// in.
///
/// Instances are immutable snapshots, built from the frame snapshot the loop thread handed the
/// bot, so nothing here reads live game state.
#[derive(Debug, Clone)]
pub struct ThreatAssessment {
    threats: Vec<EnemyThreat>,
    defended_position: Vector3,
}

impl ThreatAssessment {
    pub fn observe(
        game_objects: &[BotVisibleObject],
        enemy_side: Master,
        defended_position: Vector3,
        enemy_player_hp: i32,
    ) -> Self {
        let mut observed: Vec<EnemyThreat> = Vec::new();
        for game_object in game_objects {
            if game_object.master != enemy_side || !game_object.targetable {
                continue;
            }

            let position = game_object.position;
            let player_core = game_object.r#type == PrefabType::Player;
            observed.push(EnemyThreat {
                object_id: game_object.id,
                position,
                hp: if player_core {
                    enemy_player_hp
                } else {
                    game_object.hp
                },
                distance_to_defended_position: position.distance(defended_position),
                player_core,
            });
        }
        // stable, like List.sort
        observed.sort_by(|a, b| {
            a.distance_to_defended_position
                .total_cmp(&b.distance_to_defended_position)
        });
        Self {
            threats: observed,
            defended_position,
        }
    }

    pub fn threats(&self) -> &[EnemyThreat] {
        &self.threats
    }

    pub fn has_threats(&self) -> bool {
        !self.threats.is_empty()
    }

    /// How hard the bot is being pushed, from 0 (nothing nearby) to 1 (several enemies at the
    /// door).
    pub fn pressure(&self) -> f64 {
        let mut weighted = 0.0;
        for threat in &self.threats {
            weighted += proximity_weight(threat);
        }
        (weighted / PRESSURE_SATURATION).clamp(0.0, 1.0)
    }

    /// The lane the incoming pressure is concentrated in, as a z coordinate. Falls back to the
    /// defended position's own lane when nothing is close enough to matter.
    pub fn contested_lane_z(&self) -> f32 {
        let mut weight_sum = 0.0;
        let mut weighted_z = 0.0;
        for threat in &self.threats {
            let weight = proximity_weight(threat);
            weight_sum += weight;
            weighted_z += weight * threat.position.get_z() as f64;
        }
        if weight_sum == 0.0 {
            self.defended_position.get_z()
        } else {
            (weighted_z / weight_sum) as f32
        }
    }
}

fn proximity_weight(threat: &EnemyThreat) -> f64 {
    if threat.player_core {
        return 0.0;
    }
    (1.0 - threat.distance_to_defended_position / PRESSURE_HORIZON).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::{Component, ComponentBase};
    use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
    use crate::game::dto::Status;
    use crate::game::service::game_context::GameContext;
    use std::cell::Cell;
    use std::rc::Rc;

    const DEFENDED: Vector3 = game_config::LEFT_PLAYER_POSITION;

    struct TestMob {
        base: ComponentBase,
        hp: Cell<i32>,
    }

    impl Component for TestMob {
        fn base(&self) -> &ComponentBase {
            &self.base
        }
        crate::component_interfaces!(Mob);
    }

    impl Mob for TestMob {
        fn apply_damage(&self, _attack_info: AttackInfo) {}
    }

    fn mob_hp(game_object: &GameObject) -> Option<i32> {
        game_object
            .get_component::<TestMob>()
            .map(|mob| mob.hp.get())
    }

    fn enemy(
        context: &GameContext,
        master: Master,
        position: Vector3,
        status: Status,
    ) -> GameObjectRef {
        enemy_of(context, master, position, status, PrefabType::RockSlime)
    }

    fn enemy_of(
        context: &GameContext,
        master: Master,
        position: Vector3,
        status: Status,
        prefab: PrefabType,
    ) -> GameObjectRef {
        let game_object = GameObject::new_detached(master, prefab, position, context);
        game_object.set_status(status);
        game_object
    }

    // The assessment reads the frame snapshot, so the test objects go through it too.
    fn seen(objects: &[&GameObjectRef]) -> Vec<BotVisibleObject> {
        objects
            .iter()
            .map(|object| BotVisibleObject::of(object, &mob_hp))
            .collect()
    }

    #[test]
    fn ignores_own_objects_and_untargetable_enemies() {
        let context = GameContext::for_test();
        let ally = enemy(
            &context,
            Master::LeftPlayer,
            Vector3::new(4.0, 0.0, 5.0),
            Status::Idle,
        );
        let dying = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(4.0, 0.0, 5.0),
            Status::Dying,
        );
        let destroyed = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(4.0, 0.0, 5.0),
            Status::Destroyed,
        );
        let live = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(6.0, 0.0, 5.0),
            Status::Idle,
        );

        let threats = ThreatAssessment::observe(
            &seen(&[&ally, &dying, &destroyed, &live]),
            Master::RightPlayer,
            DEFENDED,
            100,
        );

        assert_eq!(threats.threats().len(), 1);
        assert_eq!(threats.threats()[0].object_id, live.get_id());
    }

    #[test]
    fn reads_remaining_hit_points_from_the_mob_component() {
        let context = GameContext::for_test();
        let wounded = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(6.0, 0.0, 5.0),
            Status::Idle,
        );
        wounded.add_component(Rc::new(TestMob {
            base: ComponentBase::new(&wounded),
            hp: Cell::new(7),
        }));
        wounded.flush_components();

        let threats =
            ThreatAssessment::observe(&seen(&[&wounded]), Master::RightPlayer, DEFENDED, 100);

        assert_eq!(threats.threats()[0].hp, 7);
    }

    #[test]
    fn orders_threats_by_how_close_they_are_to_the_defended_position() {
        let context = GameContext::for_test();
        let far = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(12.0, 0.0, 5.0),
            Status::Idle,
        );
        let near = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(3.0, 0.0, 5.0),
            Status::Idle,
        );

        let threats =
            ThreatAssessment::observe(&seen(&[&far, &near]), Master::RightPlayer, DEFENDED, 100);

        assert_eq!(threats.threats()[0].object_id, near.get_id());
    }

    #[test]
    fn pressure_rises_as_enemies_close_in_and_stays_zero_when_they_are_far_away() {
        let context = GameContext::for_test();
        let far = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(15.0, 0.0, 5.0),
            Status::Idle,
        );
        let distant = ThreatAssessment::observe(&seen(&[&far]), Master::RightPlayer, DEFENDED, 100);
        let door: Vec<GameObjectRef> = [5.0, 6.0, 4.0]
            .iter()
            .map(|z| {
                enemy(
                    &context,
                    Master::RightPlayer,
                    Vector3::new(2.0, 0.0, *z),
                    Status::Idle,
                )
            })
            .collect();
        let at_the_door = ThreatAssessment::observe(
            &seen(&door.iter().collect::<Vec<_>>()),
            Master::RightPlayer,
            DEFENDED,
            100,
        );

        assert_eq!(distant.pressure(), 0.0);
        assert!((0.8..=1.0).contains(&at_the_door.pressure()));
    }

    #[test]
    fn pressure_saturates_at_one_so_an_overwhelming_push_cannot_outweigh_everything_else() {
        let context = GameContext::for_test();
        let swarm: Vec<GameObjectRef> = (0..8)
            .map(|index| {
                enemy(
                    &context,
                    Master::RightPlayer,
                    Vector3::new(2.0, 0.0, 2.0 + index as f32 * 0.5),
                    Status::Idle,
                )
            })
            .collect();

        let threats = ThreatAssessment::observe(
            &seen(&swarm.iter().collect::<Vec<_>>()),
            Master::RightPlayer,
            DEFENDED,
            100,
        );

        assert_eq!(threats.pressure(), 1.0);
    }

    #[test]
    fn reports_the_lane_the_nearby_pressure_sits_in() {
        let context = GameContext::for_test();
        let one = enemy(
            &context,
            Master::RightPlayer,
            Vector3::new(4.0, 0.0, 9.0),
            Status::Idle,
        );

        let threats = ThreatAssessment::observe(&seen(&[&one]), Master::RightPlayer, DEFENDED, 100);

        assert_eq!(threats.contested_lane_z(), 9.0);
    }

    #[test]
    fn falls_back_to_the_defended_lane_when_nothing_is_close() {
        let threats = ThreatAssessment::observe(&[], Master::RightPlayer, DEFENDED, 100);

        assert!(!threats.has_threats());
        assert_eq!(threats.contested_lane_z(), DEFENDED.get_z());
    }

    #[test]
    fn marks_the_enemy_player_as_the_core_and_takes_its_hp_from_the_session() {
        let context = GameContext::for_test();
        let core = enemy_of(
            &context,
            Master::RightPlayer,
            game_config::RIGHT_PLAYER_POSITION,
            Status::Idle,
            PrefabType::Player,
        );

        let threats = ThreatAssessment::observe(&seen(&[&core]), Master::RightPlayer, DEFENDED, 63);

        let observed = threats.threats()[0];
        assert!(observed.player_core);
        assert_eq!(observed.hp, 63);
        assert_eq!(threats.pressure(), 0.0);
    }
}
