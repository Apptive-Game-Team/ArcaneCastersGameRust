//! Port of `J/game/domain/bot/CardRole.java`.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use tracing::warn;

use crate::game::domain::bot::bot_magic::BotMagic;

/// What a summon card is for, which the parameters cannot say.
///
/// Who a unit attacks is decided in its prefab initializer (`TargetMask` in about forty places),
/// not in any parameter row, and a unit's damage row looks the same whether it hits ground, air or
/// both. `wind_spirit` has 300 damage and only ever dives at flying units. So the role of each
/// summon is written down here, read from the code. A summon missing from this table has no role,
/// and the brain treats it the way it did before roles existed. Most summons are built from their
/// database row rather than a class of their own, so no test can list them; the first time a bot
/// holds a summon with no row, one WARN names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardRole {
    /// Moves, and hits ground units, buildings or the enemy base.
    Fighter,

    /// Only ever attacks flying units.
    AntiAir,

    /// Never moves; hits enemies that come within its reach.
    Defense,

    /// Never moves; pushes enemy ground units back and deals no damage.
    Pusher,

    /// Heals, shields or extends allies; does no damage of its own.
    Support,

    /// Speeds up the bot's own mana.
    Economy,
}

const BY_MAGIC_ENTRIES: [(&str, CardRole); 44] = [
    ("aqua_archer", CardRole::Fighter),
    ("bean_shooter", CardRole::Fighter),
    ("bomb_sprite", CardRole::Fighter),
    ("cloud_dragon", CardRole::Fighter),
    ("dimension_toad", CardRole::Fighter),
    ("ember_spirit_swarm", CardRole::Fighter),
    ("evil_ent", CardRole::Fighter),
    ("fire_lord_spirit", CardRole::Fighter),
    ("fire_spirit", CardRole::Fighter),
    ("magma_spirit", CardRole::Fighter),
    ("mini_rock_swarm", CardRole::Fighter),
    ("rock_golem", CardRole::Fighter),
    ("rock_mage", CardRole::Fighter),
    ("sea_serpent", CardRole::Fighter),
    ("seed_nest", CardRole::Fighter),
    ("storm_rider", CardRole::Fighter),
    ("storm_stag", CardRole::Fighter),
    ("thunder_bird_swarm", CardRole::Fighter),
    ("thunder_spirit", CardRole::Fighter),
    ("towerback", CardRole::Fighter),
    ("tree_golem", CardRole::Fighter),
    ("vine_spirit", CardRole::Fighter),
    ("wall_golem", CardRole::Fighter),
    ("water_slime_swarm", CardRole::Fighter),
    ("zap_mouse", CardRole::Fighter),
    ("bubble_spirit", CardRole::AntiAir),
    ("tower", CardRole::AntiAir),
    ("wind_spirit", CardRole::AntiAir),
    ("cannon", CardRole::Defense),
    ("crater", CardRole::Defense),
    ("dragon_tower", CardRole::Defense),
    ("electric_tower", CardRole::Defense),
    ("firework_tower", CardRole::Defense),
    ("rock_turret", CardRole::Defense),
    ("shock_trap", CardRole::Defense),
    ("titan_remnant", CardRole::Defense),
    ("vine_colony", CardRole::Defense),
    ("wind_totem", CardRole::Pusher),
    ("bubble_generator", CardRole::Support),
    ("grass_generator", CardRole::Support),
    ("healing_totem", CardRole::Support),
    ("life_tree", CardRole::Support),
    ("repair_totem", CardRole::Support),
    ("mana_well", CardRole::Economy),
];

static BY_MAGIC: LazyLock<HashMap<&'static str, CardRole>> =
    LazyLock::new(|| BY_MAGIC_ENTRIES.into_iter().collect());

// Process-wide, like Java's static ConcurrentHashMap key set: one WARN per summon name for the
// life of the server, whichever session first holds it.
static WARNED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

impl CardRole {
    /// The role of this magic, or `None` when it has none written down.
    pub fn of(magic: &dyn BotMagic) -> Option<CardRole> {
        let role = Self::of_name(magic.name());
        if role.is_none() && magic.summoning().is_some() && first_warning(magic.name()) {
            warn!(
                "[Bot] Summon {} has no CardRole; it is played as if roles did not exist",
                magic.name()
            );
        }
        role
    }

    /// Java's `of(String magicName)`.
    pub fn of_name(magic_name: &str) -> Option<CardRole> {
        BY_MAGIC.get(magic_name).copied()
    }

    /// Every magic name with a role, and the role.
    pub fn table() -> &'static HashMap<&'static str, CardRole> {
        &BY_MAGIC
    }
}

fn first_warning(magic_name: &str) -> bool {
    WARNED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(magic_name.to_string())
}
