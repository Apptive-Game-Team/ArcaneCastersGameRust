//! Port of `J/game/domain/bot/BotSkill.java`.

use std::collections::BTreeSet;

use crate::game::domain::bot::bot_capability::BotCapability;
use crate::game::domain::bot::bot_persona::BotTier;

/// How well a bot plays: which [capabilities](BotCapability) it has and how much noise it adds
/// to its own judgement.
///
/// This is the one place a tier's strength is defined. Each tier knows everything the tier below
/// it knows, plus a little more, so moving a capability between tiers is a one-line change here.
///
/// `noise_amplitude` is how far, as a fraction, each candidate's score may be randomly scaled
/// before the best is picked; 0 always takes the best play. `capabilities` is what this bot knows
/// how to do.
#[derive(Debug, Clone, PartialEq)]
pub struct BotSkill {
    noise_amplitude: f64,
    capabilities: BTreeSet<BotCapability>,
}

const COMBOS: [BotCapability; 2] = [
    BotCapability::SeedSpiritCombo,
    BotCapability::MobClusterCombo,
];

impl BotSkill {
    pub fn new(
        noise_amplitude: f64,
        capabilities: impl IntoIterator<Item = BotCapability>,
    ) -> Self {
        Self {
            noise_amplitude,
            capabilities: capabilities.into_iter().collect(),
        }
    }

    pub fn noise_amplitude(&self) -> f64 {
        self.noise_amplitude
    }

    pub fn capabilities(&self) -> &BTreeSet<BotCapability> {
        &self.capabilities
    }

    pub fn has(&self, capability: BotCapability) -> bool {
        self.capabilities.contains(&capability)
    }

    /// A copy that also knows the given capabilities.
    pub fn with(&self, added: &[BotCapability]) -> Self {
        let mut next = self.capabilities.clone();
        next.extend(added.iter().copied());
        Self::new(self.noise_amplitude, next)
    }

    /// A copy that has forgotten the given capabilities.
    pub fn without(&self, removed: &[BotCapability]) -> Self {
        let mut next = self.capabilities.clone();
        for capability in removed {
            next.remove(capability);
        }
        Self::new(self.noise_amplitude, next)
    }

    /// The skill each tier plays with.
    ///
    /// HOSPITALITY knows nothing beyond the base scorer on purpose: it plays to lose through
    /// `HospitalityDirector`, and every capability here exists to win. INTRO keeps exactly the
    /// play every ordinary tier had before capabilities existed.
    pub fn for_tier(tier: BotTier) -> Self {
        match tier {
            BotTier::Hospitality => Self::new(0.0, []),
            BotTier::Intro => Self::new(0.50, COMBOS),
            BotTier::Beginner => Self::new(0.30, COMBOS).with(&[BotCapability::StrongestLane]),
            BotTier::Intermediate => Self::for_tier(BotTier::Beginner).with_noise(0.18).with(&[
                BotCapability::Lethal,
                BotCapability::SummonStrength,
                BotCapability::ThreatStrength,
            ]),
            BotTier::Advanced => Self::for_tier(BotTier::Intermediate)
                .with_noise(0.08)
                .with(&[
                    BotCapability::AllyCover,
                    BotCapability::ManaDiscipline,
                    BotCapability::RolePlacement,
                    BotCapability::SummonRelevance,
                    BotCapability::GamePlan,
                ]),
            BotTier::Elite => Self::for_tier(BotTier::Advanced)
                .with_noise(0.0)
                .with(&[BotCapability::LeadTargeting]),
        }
    }

    fn with_noise(&self, amplitude: f64) -> Self {
        Self::new(amplitude, self.capabilities.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDINARY_TIERS: [BotTier; 5] = [
        BotTier::Intro,
        BotTier::Beginner,
        BotTier::Intermediate,
        BotTier::Advanced,
        BotTier::Elite,
    ];

    // 접대 봇은 지기 위해 두므로, 이기기 위한 능력은 하나도 갖지 않는다.
    #[test]
    fn hospitality_knows_nothing_beyond_the_base_scorer() {
        let skill = BotSkill::for_tier(BotTier::Hospitality);

        assert!(skill.capabilities().is_empty());
        assert_eq!(skill.noise_amplitude(), 0.0);
    }

    // INTRO는 능력이 생기기 전 일반 티어가 하던 플레이를 그대로 한다.
    #[test]
    fn intro_plays_exactly_as_every_ordinary_tier_did_before() {
        assert_eq!(
            BotSkill::for_tier(BotTier::Intro).capabilities(),
            &BTreeSet::from(COMBOS)
        );
    }

    #[test]
    fn each_tier_knows_everything_the_tier_below_knows_and_is_no_noisier() {
        for pair in ORDINARY_TIERS.windows(2) {
            let lower = BotSkill::for_tier(pair[0]);
            let higher = BotSkill::for_tier(pair[1]);

            assert!(higher.capabilities().is_superset(lower.capabilities()));
            assert!(higher.noise_amplitude() <= lower.noise_amplitude());
        }
    }

    #[test]
    fn elite_knows_every_capability() {
        assert_eq!(
            BotSkill::for_tier(BotTier::Elite).capabilities(),
            &BTreeSet::from(BotCapability::ALL)
        );
    }

    // The values the free `noise_amplitude(tier)` returned before skills replaced it.
    #[test]
    fn keeps_the_noise_each_tier_had_before_skills() {
        let noise = |tier| BotSkill::for_tier(tier).noise_amplitude();
        assert_eq!(noise(BotTier::Hospitality), 0.0);
        assert_eq!(noise(BotTier::Intro), 0.50);
        assert_eq!(noise(BotTier::Beginner), 0.30);
        assert_eq!(noise(BotTier::Intermediate), 0.18);
        assert_eq!(noise(BotTier::Advanced), 0.08);
        assert_eq!(noise(BotTier::Elite), 0.0);
    }

    #[test]
    fn with_and_without_return_adjusted_copies() {
        let base = BotSkill::new(0.1, [BotCapability::Lethal]);

        let added = base.with(&[BotCapability::AllyCover]);
        let removed = added.without(&[BotCapability::Lethal]);

        assert_eq!(
            base.capabilities(),
            &BTreeSet::from([BotCapability::Lethal])
        );
        assert_eq!(
            added.capabilities(),
            &BTreeSet::from([BotCapability::Lethal, BotCapability::AllyCover])
        );
        assert_eq!(
            removed.capabilities(),
            &BTreeSet::from([BotCapability::AllyCover])
        );
        assert_eq!(removed.noise_amplitude(), 0.1);
    }
}
