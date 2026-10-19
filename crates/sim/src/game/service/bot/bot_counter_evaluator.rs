//! Port of `J/game/service/bot/BotCounterEvaluator.java`.

use std::sync::Arc;

use tracing::warn;

use crate::game::domain::bot::bot_magic::BotMagic;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::service::bot::magic_metadata_service::MagicMetadataService;
use crate::game::service::bot::tag_catalog::{TagCatalog, TagLookupError};

/// What `BotBrain` asks of the counter table. Java's tests mock `BotCounterEvaluator` for this;
/// the brain holds the trait so a test can do the same.
pub trait BotCounterScorer: Send + Sync {
    /// How much this magic beats what the enemy has on the field.
    fn evaluate(&self, magic: &dyn BotMagic, enemies: &[BotVisibleObject]) -> f64;

    /// How much what the enemy has on the field beats this magic - the same table read the other
    /// way round. A bot that is meant to lose needs this: it still commits a real unit every
    /// time, but the unit it commits is the one the enemy board answers best. Scoring low on
    /// `evaluate` is not the same thing, because that only says "this does not beat them" and is
    /// satisfied by anything irrelevant.
    fn evaluate_vulnerability(&self, magic: &dyn BotMagic, enemies: &[BotVisibleObject]) -> f64;
}

pub struct BotCounterEvaluator {
    magic_metadata_service: Arc<MagicMetadataService>,
    tag_catalog: Arc<dyn TagCatalog>,
}

/// Which side of the matchup is the attacker in the counter table lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Attacking,
    Defending,
}

impl BotCounterEvaluator {
    pub fn new(
        magic_metadata_service: Arc<MagicMetadataService>,
        tag_catalog: Arc<dyn TagCatalog>,
    ) -> Self {
        Self {
            magic_metadata_service,
            tag_catalog,
        }
    }

    fn score(
        &self,
        magic: &dyn BotMagic,
        enemies: &[BotVisibleObject],
        direction: Direction,
    ) -> f64 {
        if magic.id() <= 0 || enemies.is_empty() {
            return 0.0;
        }
        match self.try_score(magic, enemies, direction) {
            Ok(score) => score,
            Err(error) => {
                warn!(
                    "[BotCounterEvaluator] Counter scoring unavailable; using neutral score. magic={}: {}",
                    magic.id(),
                    error
                );
                0.0
            }
        }
    }

    fn try_score(
        &self,
        magic: &dyn BotMagic,
        enemies: &[BotVisibleObject],
        direction: Direction,
    ) -> Result<f64, TagLookupError> {
        let magic_tags = self.magic_metadata_service.get_magic_tags(magic.id())?;
        if magic_tags.is_empty() {
            return Ok(0.0);
        }

        let mut score = 0.0;
        for enemy in enemies {
            let enemy_tags = self.tag_catalog.get_game_object_tags(enemy.r#type)?;
            score += if direction == Direction::Attacking {
                self.tag_catalog
                    .get_counter_weight(&magic_tags, &enemy_tags)?
            } else {
                self.tag_catalog
                    .get_counter_weight(&enemy_tags, &magic_tags)?
            };
        }
        Ok(score)
    }
}

impl BotCounterScorer for BotCounterEvaluator {
    fn evaluate(&self, magic: &dyn BotMagic, enemies: &[BotVisibleObject]) -> f64 {
        self.score(magic, enemies, Direction::Attacking)
    }

    fn evaluate_vulnerability(&self, magic: &dyn BotMagic, enemies: &[BotVisibleObject]) -> f64 {
        self.score(magic, enemies, Direction::Defending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::bot::bot_spell_stats::test_support::TestMagic;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::service::bot::tag_catalog::TagSet;
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    fn tags(names: &[&str]) -> TagSet {
        Arc::new(names.iter().map(|name| name.to_string()).collect())
    }

    /// Stands in for the mocked `TagRepository`: magic 7 carries `CAT_Small`, every game object
    /// `CAT_AoE`, and the weight of each direction is set per test.
    struct FakeTags {
        magic_tags: TagSet,
        attacking_weight: f64,
        defending_weight: f64,
        failing: bool,
        asked: Mutex<Vec<(BTreeSet<String>, BTreeSet<String>)>>,
    }

    impl FakeTags {
        fn new(attacking_weight: f64, defending_weight: f64) -> Self {
            Self {
                magic_tags: tags(&["CAT_Small"]),
                attacking_weight,
                defending_weight,
                failing: false,
                asked: Mutex::new(Vec::new()),
            }
        }
    }

    impl TagCatalog for FakeTags {
        fn get_magic_tags(&self, _: i64) -> Result<TagSet, TagLookupError> {
            Ok(self.magic_tags.clone())
        }
        fn get_game_object_tags(&self, _: PrefabType) -> Result<TagSet, TagLookupError> {
            Ok(tags(&["CAT_AoE"]))
        }
        fn get_counter_weight(
            &self,
            attacker: &BTreeSet<String>,
            target: &BTreeSet<String>,
        ) -> Result<f64, TagLookupError> {
            if self.failing {
                return Err(TagLookupError("no such table".to_string()));
            }
            self.asked
                .lock()
                .unwrap()
                .push((attacker.clone(), target.clone()));
            Ok(if attacker.contains("CAT_Small") {
                self.attacking_weight
            } else {
                self.defending_weight
            })
        }
        fn invalidate_cache(&self) {}
    }

    fn evaluator(fake: FakeTags) -> (BotCounterEvaluator, Arc<FakeTags>) {
        let fake = Arc::new(fake);
        let service = Arc::new(MagicMetadataService::new(fake.clone()));
        (BotCounterEvaluator::new(service, fake.clone()), fake)
    }

    fn enemies() -> Vec<BotVisibleObject> {
        vec![BotVisibleObject {
            id: 1,
            master: Master::RightPlayer,
            r#type: PrefabType::FireSpirit,
            position: Vector3::new(0.0, 0.0, 0.0),
            hp: 10,
            mob: true,
            targetable: true,
        }]
    }

    fn magic() -> TestMagic {
        TestMagic::offensive(7, "magic")
    }

    #[test]
    fn scores_the_magic_as_the_attacker_when_asked_how_much_it_beats_the_field() {
        let (evaluator, fake) = evaluator(FakeTags::new(3.0, 0.0));

        assert_eq!(evaluator.evaluate(&magic(), &enemies()), 3.0);
        let asked = fake.asked.lock().unwrap();
        assert_eq!(asked[0].0, BTreeSet::from(["CAT_Small".to_string()]));
        assert_eq!(asked[0].1, BTreeSet::from(["CAT_AoE".to_string()]));
    }

    // The whole point of the second direction: an AoE board answers a swarm of small units, and
    // the bot that is meant to lose has to be able to see that and walk into it.
    #[test]
    fn scores_the_enemy_as_the_attacker_when_asked_how_much_the_field_beats_it() {
        let (evaluator, fake) = evaluator(FakeTags::new(0.0, 2.0));

        assert_eq!(evaluator.evaluate_vulnerability(&magic(), &enemies()), 2.0);
        let asked = fake.asked.lock().unwrap();
        assert_eq!(asked[0].0, BTreeSet::from(["CAT_AoE".to_string()]));
        assert_eq!(asked[0].1, BTreeSet::from(["CAT_Small".to_string()]));
    }

    #[test]
    fn both_directions_stay_neutral_when_the_magic_carries_no_tags() {
        let mut fake = FakeTags::new(3.0, 2.0);
        fake.magic_tags = tags(&[]);
        let (evaluator, _) = evaluator(fake);

        assert_eq!(evaluator.evaluate(&magic(), &enemies()), 0.0);
        assert_eq!(evaluator.evaluate_vulnerability(&magic(), &enemies()), 0.0);
    }

    // The tables this reads did not exist in production until recently, so the swallow is load
    // bearing: a bot must keep playing when counter data is unavailable.
    #[test]
    fn both_directions_fall_back_to_neutral_when_the_lookup_fails() {
        let mut fake = FakeTags::new(3.0, 2.0);
        fake.failing = true;
        let (evaluator, _) = evaluator(fake);

        assert_eq!(evaluator.evaluate(&magic(), &enemies()), 0.0);
        assert_eq!(evaluator.evaluate_vulnerability(&magic(), &enemies()), 0.0);
    }

    #[test]
    fn an_unknown_magic_id_or_an_empty_field_is_neutral() {
        let (evaluator, _) = evaluator(FakeTags::new(3.0, 2.0));

        assert_eq!(
            evaluator.evaluate(&TestMagic::offensive(0, "none"), &enemies()),
            0.0
        );
        assert_eq!(evaluator.evaluate(&magic(), &[]), 0.0);
    }
}
