//! Port of `J/game/domain/bot/ThreatAssessment.java`.

use std::collections::HashMap;

use crate::game::domain::bot::bot_side_util;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::enemy_threat::EnemyThreat;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

/// Beyond this distance an enemy no longer contributes to defensive pressure.
pub const PRESSURE_HORIZON: f64 = 9.0;

/// Weighted threat count at which pressure is considered maximal.
pub const PRESSURE_SATURATION: f64 = 3.0;

/// Threats whose z coordinates sit closer than this push down the same lane.
pub const LANE_GROUPING_GAP: f64 = 2.5;

/// How much of an allied defender's strength cancels an enemy's. Below one on purpose: a bot that
/// counts every ally as a full answer stops defending one unit too early.
pub const ALLY_COVER_WEIGHT: f64 = 0.8;

/// What the bot knows about hostile objects on the field this tick: which ones can still be hit,
/// how much pressure they put on the position the bot defends, and which lane that pressure sits
/// in.
///
/// Instances are immutable snapshots, built from the frame snapshot the loop thread handed the
/// bot, so nothing here reads live game state.
#[derive(Debug, Clone)]
pub struct ThreatAssessment {
    threats: Vec<EnemyThreat>,
    defenders: Vec<Defender>,
    defended_position: Vector3,
}

#[derive(Debug, Clone, Copy)]
struct Defender {
    position: Vector3,
    distance_to_defended_position: f64,
    strength: f64,
}

impl ThreatAssessment {
    /// Every enemy counts as one unit and allies are not considered.
    pub fn observe(
        game_objects: &[BotVisibleObject],
        enemy_side: Master,
        defended_position: Vector3,
        enemy_player_hp: i32,
    ) -> Self {
        Self::observe_with_strength(
            game_objects,
            enemy_side,
            defended_position,
            enemy_player_hp,
            &|_| 1.0,
            false,
        )
    }

    /// Java's six-argument `observe`. `strength` is how many average units an object counts as
    /// in pressure; `ally_cover` is whether allied units near the defended lane take pressure off.
    pub fn observe_with_strength(
        game_objects: &[BotVisibleObject],
        enemy_side: Master,
        defended_position: Vector3,
        enemy_player_hp: i32,
        strength: &dyn Fn(&BotVisibleObject) -> f64,
        ally_cover: bool,
    ) -> Self {
        let ally_side = bot_side_util::get_enemy_side(enemy_side);
        let mut observed: Vec<EnemyThreat> = Vec::new();
        let mut defenders: Vec<Defender> = Vec::new();
        for game_object in game_objects {
            if !game_object.targetable {
                continue;
            }
            let position = game_object.position;
            let player_core = game_object.r#type == PrefabType::Player;

            if game_object.master == enemy_side {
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
                    strength: if player_core {
                        0.0
                    } else {
                        strength(game_object)
                    },
                });
            } else if ally_cover
                && game_object.master == ally_side
                && game_object.mob
                && !player_core
            {
                defenders.push(Defender {
                    position,
                    distance_to_defended_position: position.distance(defended_position),
                    strength: strength(game_object),
                });
            }
        }
        sort_by_distance(&mut observed);
        Self {
            threats: observed,
            defenders,
            defended_position,
        }
    }

    pub fn threats(&self) -> &[EnemyThreat] {
        &self.threats
    }

    pub fn has_threats(&self) -> bool {
        !self.threats.is_empty()
    }

    /// How hard the bot is being pushed, from 0 (nothing nearby, or already held) to 1 (more at
    /// the door than what stands in their way).
    pub fn pressure(&self) -> f64 {
        let mut weighted = 0.0;
        for threat in &self.threats {
            weighted += proximity_weight(threat) * threat.strength;
        }
        let mut cover = 0.0;
        for defender in &self.defenders {
            if self.holds_a_pressing_lane(defender) {
                cover +=
                    proximity_weight_at(defender.distance_to_defended_position) * defender.strength;
            }
        }
        ((weighted - ALLY_COVER_WEIGHT * cover) / PRESSURE_SATURATION).clamp(0.0, 1.0)
    }

    /// The lane the incoming pressure is concentrated in, as a z coordinate: the weighted average
    /// of every pressing threat. Falls back to the defended position's own lane when nothing is
    /// close enough to matter.
    pub fn contested_lane_z(&self) -> f32 {
        self.weighted_lane_z(&self.threats)
    }

    /// The single lane pushing hardest, as a z coordinate. Unlike
    /// [`contested_lane_z`](Self::contested_lane_z), two lanes pushing at once do not average out
    /// to the empty space between them.
    pub fn strongest_lane_z(&self) -> f32 {
        let mut pressing: Vec<EnemyThreat> = self
            .threats
            .iter()
            .filter(|threat| lane_weight(threat) > 0.0)
            .copied()
            .collect();
        // stable, like Stream.sorted
        pressing.sort_by(|a, b| a.position.get_z().total_cmp(&b.position.get_z()));
        if pressing.is_empty() {
            return self.defended_position.get_z();
        }

        let mut heaviest: Vec<EnemyThreat> = Vec::new();
        let mut heaviest_weight = -1.0;
        let mut lane: Vec<EnemyThreat> = Vec::new();
        for threat in pressing {
            let starts_new_lane = lane.last().is_some_and(|last| {
                (threat.position.get_z() - last.position.get_z()) as f64 > LANE_GROUPING_GAP
            });
            if starts_new_lane {
                let weight = total_lane_weight(&lane);
                let finished = std::mem::take(&mut lane);
                if weight > heaviest_weight {
                    heaviest = finished;
                    heaviest_weight = weight;
                }
            }
            lane.push(threat);
        }
        if total_lane_weight(&lane) > heaviest_weight {
            heaviest = lane;
        }
        self.weighted_lane_z(&heaviest)
    }

    /// The same assessment with every threat moved along its velocity for the given time. Threats
    /// with no known velocity stay where they are, and so do the defenders.
    pub fn led_by(&self, velocities: &HashMap<i32, Vector3>, seconds: f64) -> ThreatAssessment {
        if velocities.is_empty() || seconds <= 0.0 {
            return self.clone();
        }
        let mut moved: Vec<EnemyThreat> = self
            .threats
            .iter()
            .map(|threat| match velocities.get(&threat.object_id) {
                None => *threat,
                Some(velocity) => threat.moved_to(
                    threat.position.plus(velocity.multiply(seconds as f32)),
                    self.defended_position,
                ),
            })
            .collect();
        sort_by_distance(&mut moved);
        Self {
            threats: moved,
            defenders: self.defenders.clone(),
            defended_position: self.defended_position,
        }
    }

    fn weighted_lane_z(&self, lane: &[EnemyThreat]) -> f32 {
        let mut weight_sum = 0.0;
        let mut weighted_z = 0.0;
        for threat in lane {
            let weight = lane_weight(threat);
            weight_sum += weight;
            weighted_z += weight * threat.position.get_z() as f64;
        }
        if weight_sum == 0.0 {
            self.defended_position.get_z()
        } else {
            (weighted_z / weight_sum) as f32
        }
    }

    // A defender only answers pressure in its own lane; one in the far lane is no help here.
    fn holds_a_pressing_lane(&self, defender: &Defender) -> bool {
        self.threats.iter().any(|threat| {
            proximity_weight(threat) > 0.0
                && ((threat.position.get_z() - defender.position.get_z()).abs() as f64)
                    <= LANE_GROUPING_GAP
        })
    }
}

// stable, like List.sort
fn sort_by_distance(threats: &mut [EnemyThreat]) {
    threats.sort_by(|a, b| {
        a.distance_to_defended_position
            .total_cmp(&b.distance_to_defended_position)
    });
}

fn total_lane_weight(lane: &[EnemyThreat]) -> f64 {
    let mut sum = 0.0;
    for threat in lane {
        sum += lane_weight(threat);
    }
    sum
}

// Strength decides which lane matters. With strength off every threat weighs one, which is how
// lanes were weighed before strength existed.
fn lane_weight(threat: &EnemyThreat) -> f64 {
    proximity_weight(threat) * threat.strength
}

fn proximity_weight(threat: &EnemyThreat) -> f64 {
    if threat.player_core {
        return 0.0;
    }
    proximity_weight_at(threat.distance_to_defended_position)
}

fn proximity_weight_at(distance_to_defended_position: f64) -> f64 {
    (1.0 - distance_to_defended_position / PRESSURE_HORIZON).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
    use crate::game::dto::Status;
    use crate::game::service::game_context::GameContext;

    const DEFENDED: Vector3 = game_config::LEFT_PLAYER_POSITION;

    fn mob_hp(game_object: &GameObject) -> Option<i32> {
        game_object
            .get_component::<dyn Mob>()
            .map(|mob| mob.get_hp())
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
        let mob = DummyMob::new(&wounded, 10);
        mob.mob_base().set_hp(7);
        wounded.add_component(mob);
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

// ThreatAssessmentCapabilityTest
#[cfg(test)]
mod capability_tests {
    use super::*;

    const DEFENDED: Vector3 = Vector3::new(1.0, 0.0, 5.0);

    fn observe(objects: &[BotVisibleObject], ally_cover: bool) -> ThreatAssessment {
        ThreatAssessment::observe_with_strength(
            objects,
            Master::RightPlayer,
            DEFENDED,
            100,
            &|_| 1.0,
            ally_cover,
        )
    }

    fn unit(id: i32, master: Master, position: Vector3) -> BotVisibleObject {
        BotVisibleObject {
            id,
            master,
            r#type: PrefabType::FireSpirit,
            position,
            hp: 10,
            mob: true,
            targetable: true,
        }
    }

    fn enemy(id: i32, position: Vector3) -> BotVisibleObject {
        unit(id, Master::RightPlayer, position)
    }

    fn ally(id: i32, position: Vector3) -> BotVisibleObject {
        unit(id, Master::LeftPlayer, position)
    }

    // 위아래 두 라인이 동시에 밀려오면 평균은 아무도 없는 가운데를 가리킨다.
    #[test]
    fn strongest_lane_does_not_average_two_lanes_into_the_empty_middle() {
        let threats = observe(
            &[
                enemy(1, Vector3::new(4.0, 0.0, 1.0)),
                enemy(2, Vector3::new(4.0, 0.0, 1.5)),
                enemy(3, Vector3::new(4.0, 0.0, 9.0)),
            ],
            false,
        );

        assert!((3.0..=5.0).contains(&threats.contested_lane_z()));
        assert!((threats.strongest_lane_z() - 1.25).abs() <= 0.05);
    }

    #[test]
    fn strongest_lane_falls_back_to_the_defended_lane_when_nothing_presses() {
        let threats = observe(&[enemy(1, Vector3::new(16.0, 0.0, 1.0))], false);

        assert_eq!(threats.strongest_lane_z(), DEFENDED.get_z());
    }

    // 강한 유닛 하나는 약한 유닛 셋보다 더 무겁게 잡혀야 한다.
    #[test]
    fn strength_decides_which_lane_is_strongest() {
        let golem = enemy(1, Vector3::new(4.0, 0.0, 9.0));
        let objects = [
            golem,
            enemy(2, Vector3::new(4.0, 0.0, 1.0)),
            enemy(3, Vector3::new(4.0, 0.0, 1.5)),
        ];

        let threats = ThreatAssessment::observe_with_strength(
            &objects,
            Master::RightPlayer,
            DEFENDED,
            100,
            &|object| if object.id == golem.id { 3.0 } else { 0.5 },
            false,
        );

        assert_eq!(threats.strongest_lane_z(), 9.0);
    }

    #[test]
    fn strength_raises_pressure() {
        let objects = [enemy(1, Vector3::new(4.0, 0.0, 5.0))];

        let counted = ThreatAssessment::observe_with_strength(
            &objects,
            Master::RightPlayer,
            DEFENDED,
            100,
            &|_| 1.0,
            false,
        )
        .pressure();
        let weighed = ThreatAssessment::observe_with_strength(
            &objects,
            Master::RightPlayer,
            DEFENDED,
            100,
            &|_| 2.0,
            false,
        )
        .pressure();

        assert!(weighed > counted);
    }

    #[test]
    fn allies_in_the_same_lane_take_pressure_off() {
        let objects = [
            enemy(1, Vector3::new(4.0, 0.0, 5.0)),
            ally(2, Vector3::new(3.0, 0.0, 5.0)),
        ];

        let ignored = observe(&objects, false).pressure();
        let covered = observe(&objects, true).pressure();

        assert!(covered < ignored);
    }

    #[test]
    fn an_ally_in_the_other_lane_is_no_cover() {
        let objects = [
            enemy(1, Vector3::new(4.0, 0.0, 1.0)),
            ally(2, Vector3::new(3.0, 0.0, 9.0)),
        ];

        assert_eq!(
            observe(&objects, true).pressure(),
            observe(&objects, false).pressure()
        );
    }

    #[test]
    fn led_by_moves_threats_along_their_velocity() {
        let threats = observe(&[enemy(1, Vector3::new(8.0, 0.0, 5.0))], false);

        let led = threats.led_by(&HashMap::from([(1, Vector3::new(-2.0, 0.0, 0.0))]), 0.5);

        let moved = led.threats()[0];
        assert_eq!(moved.position, Vector3::new(7.0, 0.0, 5.0));
        assert!((moved.distance_to_defended_position - 6.0).abs() <= 1e-6);
        assert_eq!(threats.threats()[0].position, Vector3::new(8.0, 0.0, 5.0));
    }
}
