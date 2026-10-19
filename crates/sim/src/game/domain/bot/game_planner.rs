//! Port of `J/game/domain/bot/GamePlanner.java`.
//!
//! Saves for a wave of fighters and releases it on one spot, instead of spending each tick's
//! mana.
//!
//! The value scorer picks the best card per mana every tick, so it spends mana as soon as it has
//! any and never casts what it cannot pay for at once. With a [`CardRole::Fighter`] of at least
//! [`WAVE_CARD_COST`] mana in hand, and a deck built for it ([`DeckProfile::waves_pay_off`]), the
//! bot saves until every fighter in hand is affordable together, then puts them down one tick
//! after another on one spot, so they arrive at once instead of being picked off one by one. A
//! fighter of ours still standing near our base is a wave being released; the next one joins it.
//! When the deck is unknown, a dear fighter in hand is enough.
//!
//! The brain only asks while calm and not overdue; pressure goes to the value scorer. Saving stops
//! [`CAP_MARGIN`] mana short of the cap, since income past the cap is lost.
//!
//! Stateless: whether a wave is being released is read off the board, so asking twice in one
//! tick, as the LLM decision sources do, changes nothing.

use crate::game::domain::bot::bot_magic::MagicRef;
use crate::game::domain::bot::bot_spell_stats::UNKNOWN_MANA_COST;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::card_role::CardRole;
use crate::game::domain::bot::deck_profile::DeckProfile;
use crate::game::domain::bot::scored_play::ScoredPlay;
use crate::game::domain::bot::think_context::ThinkContext;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::domain::parameters::Parameters;
use crate::game::service::bot::tag_catalog;

pub const WAVE_RULE: &str = "plan.wave";

/// A fighter at least this dear is worth saving for. At 35 the bot saved for thunder_spirit on the
/// Skies deck and cast chain_lightning at the enemy base 5 times a game instead of 12, and lost 23
/// of 25; the 80 mana fighters of a big deck are what saving pays off for.
pub const WAVE_CARD_COST: i32 = 50;
/// Our own fighter this close to our base is a wave still being released.
pub const STAGING_DISTANCE: f64 = 5.0;
/// Saving stops this far below the mana cap.
pub const CAP_MARGIN: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    None,
    Save,
    Wave,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    pub play: Option<ScoredPlay>,
}

impl Plan {
    pub const NONE: Plan = Plan {
        kind: Kind::None,
        play: None,
    };
    pub const SAVE: Plan = Plan {
        kind: Kind::Save,
        play: None,
    };

    pub fn saving(&self) -> bool {
        self.kind == Kind::Save
    }
}

struct Fighter<'a> {
    magic: &'a MagicRef,
    cost: i32,
}

/// `deck`: what the whole deck is built for, or [`DeckProfile::UNKNOWN`]. `placement`: where the
/// brain would put a summon right now.
pub fn plan(
    context: &ThinkContext<'_>,
    max_mana: i32,
    parameters: &Parameters,
    deck: DeckProfile,
    placement: &dyn Fn(&MagicRef) -> Vector3,
) -> Plan {
    if deck.known() && !deck.waves_pay_off() {
        return Plan::NONE;
    }
    let fighters: Vec<Fighter<'_>> = context
        .hand
        .iter()
        .filter(|magic| {
            magic.summoning().is_some() && CardRole::of(magic.as_ref()) == Some(CardRole::Fighter)
        })
        .map(|magic| Fighter {
            magic,
            cost: context.spell_stats.mana_cost(magic.as_ref()),
        })
        .filter(|fighter| fighter.cost > 0 && fighter.cost < UNKNOWN_MANA_COST)
        .collect();
    if !fighters
        .iter()
        .any(|fighter| fighter.cost >= WAVE_CARD_COST)
    {
        return Plan::NONE;
    }
    let mana = context.mana;
    let total: i32 = fighters.iter().map(|fighter| fighter.cost).sum();
    let dearest = fighters
        .iter()
        .map(|fighter| fighter.cost)
        .max()
        .unwrap_or(0);
    let cap = if max_mana > 0 {
        max_mana - CAP_MARGIN
    } else {
        i32::MAX
    };
    let target = dearest.max(total.min(cap));
    let forming = forming_wave(context, parameters);
    // Stream.max keeps the earlier of equal elements
    let mut next: Option<&Fighter<'_>> = None;
    for fighter in fighters.iter().filter(|fighter| fighter.cost <= mana) {
        if next.is_none_or(|current| fighter.cost > current.cost) {
            next = Some(fighter);
        }
    }
    if let Some(fighter) = next.filter(|_| mana >= target || forming.is_some()) {
        let spot = match &forming {
            Some(object) => object.position,
            None => placement(fighter.magic),
        };
        let reason = format!(
            "{}{}.",
            if forming.is_some() {
                "Joins the wave forming near our base: ".to_string()
            } else {
                format!("Releases a wave at mana {mana}: ")
            },
            fighter.magic.name()
        );
        return Plan {
            kind: Kind::Wave,
            play: Some(context.scored(fighter.magic, spot, fighter.cost, 1.0, WAVE_RULE, reason)),
        };
    }
    if mana >= cap {
        return Plan::NONE;
    }
    Plan::SAVE
}

/// Our moving unit nearest our base, when it still stands within [`STAGING_DISTANCE`] of it.
fn forming_wave(context: &ThinkContext<'_>, parameters: &Parameters) -> Option<BotVisibleObject> {
    let mut nearest: Option<(f64, BotVisibleObject)> = None;
    for object in context
        .objects
        .iter()
        .filter(|object| object.master == context.bot_side)
        .filter(|object| object.mob)
        .filter(|object| object.targetable)
        .filter(|object| object.r#type != PrefabType::Player)
        .filter(|object| moves(object.r#type, parameters))
        .filter(|object| object.position.distance(context.player_pos) <= STAGING_DISTANCE)
    {
        let distance = object.position.distance(context.player_pos);
        // Stream.min keeps the earlier of equal elements
        if nearest.is_none_or(|(best, _)| distance.total_cmp(&best).is_lt()) {
            nearest = Some((distance, *object));
        }
    }
    nearest.map(|(_, object)| object)
}

fn moves(prefab_type: PrefabType, parameters: &Parameters) -> bool {
    parameters.get_value_or_default(
        tag_catalog::to_game_object_name(prefab_type),
        ParameterKey::Speed,
        0.0,
    ) > 0.0
}
