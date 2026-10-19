//! Port of `J/game/domain/bot/BotCapability.java`.

/// One piece of play a bot either knows or does not.
///
/// Difficulty used to be a single noise dial on top of one fixed way of playing. Each variant here
/// is a decision the brain can make better, switched on per tier by
/// [`BotSkill`](crate::game::domain::bot::bot_skill::BotSkill), so a weaker bot is not only a
/// noisier copy of a strong one but one that genuinely knows less.
///
/// Adding a tactic means adding a variant, reading it where the decision is made (or writing a
/// [`PriorityRule`](crate::game::domain::bot::priority_rule::PriorityRule) that names it), and
/// granting it to the tiers that should have it in `BotSkill::for_tier`.
///
/// The derived `Ord` follows declaration order, which is how Java's `EnumSet` iterates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BotCapability {
    /// Feed an allied SeedSpirit with Vine Toss or Overgrowth before anything else.
    SeedSpiritCombo,

    /// Drop an explosion on three or more enemy mobs standing together.
    MobClusterCombo,

    /// Finish the enemy player when one affordable spell in hand can.
    Lethal,

    /// Defend the single most pressured lane. Without it the bot averages every incoming lane
    /// and, when two lanes push at once, places its blocker in the empty space between them.
    StrongestLane,

    /// Price a summon by the combat power it buys per mana. Without it every summon is worth the
    /// same flat amount, so dividing by cost always picks the cheapest one in hand.
    SummonStrength,

    /// Weigh enemy pressure by each unit's combat power rather than counting bodies.
    ThreatStrength,

    /// Let allied units already standing in defence take pressure off, instead of
    /// over-defending.
    AllyCover,

    /// While nothing is pushing, save up for a clearly better card in hand instead of spending at
    /// once.
    ManaDiscipline,

    /// Put ranged units behind the line a melee blocker would hold.
    RolePlacement,

    /// Aim blasts where moving enemies will be once the cast actually goes out.
    LeadTargeting,

    /// Skip a summon that has nothing to do on the field
    /// ([`summon_relevance`](crate::game::domain::bot::summon_relevance)): an anti-air unit with
    /// no enemy flyer, a building that waits for enemies when none is coming. Mana near the cap
    /// may still go to one, so a dead card does not block a hand slot forever.
    SummonRelevance,

    /// Play a plan across casts ([`game_planner`](crate::game::domain::bot::game_planner)): save
    /// for a wave of fighters and release it on one spot, or swarm the lane with cheap fighters,
    /// instead of spending each tick's mana at once.
    GamePlan,
}

impl BotCapability {
    /// `BotCapability.values()`, in declaration order.
    pub const ALL: [BotCapability; 12] = [
        BotCapability::SeedSpiritCombo,
        BotCapability::MobClusterCombo,
        BotCapability::Lethal,
        BotCapability::StrongestLane,
        BotCapability::SummonStrength,
        BotCapability::ThreatStrength,
        BotCapability::AllyCover,
        BotCapability::ManaDiscipline,
        BotCapability::RolePlacement,
        BotCapability::LeadTargeting,
        BotCapability::SummonRelevance,
        BotCapability::GamePlan,
    ];
}
