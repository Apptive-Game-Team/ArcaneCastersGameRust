//! Port of `J/game/domain/magic/ObjectSummoningMagic.java`.

use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameters::Parameters;

/// A magic that leaves lasting bodies on the field, and what it leaves.
///
/// The bot needs to price a board it did not build: to stay weaker than the player, the
/// hospitality bot has to know what the player's units cost to summon. The only honest source for
/// "which magic produces this prefab" is the magic that produces it, so the link is declared here
/// rather than kept as data beside the objects. A name match does not work - `ember_spirit_swarm`
/// puts down `ember_spirit` - and a hand-maintained column would be one more thing to forget when
/// a unit is added.
///
/// Implemented by the summoning families only. Shots, drops and explosions create objects too,
/// but those are in flight rather than standing on the field, and counting them as board presence
/// would price a passing projectile like a unit.
///
/// A magic exposes it through [`Magic::as_object_summoning`](super::Magic::as_object_summoning),
/// the port of `magic instanceof ObjectSummoningMagic`.
pub trait ObjectSummoningMagic {
    /// The prefab this magic puts on the field.
    fn summoned_prefab(&self) -> PrefabType;

    /// How many bodies one cast puts down. The per-unit price is the recipe's cost divided by
    /// this, so a swarm on the field adds up to what the swarm cost rather than to that cost times
    /// its size. Java reads it from parameters injected into the bean; the port passes them in.
    fn summoned_quantity(&self, _parameters: &Parameters) -> i32 {
        1
    }

    /// Whether the bodies appear in the air. Flyers may be placed over anything, and cast
    /// placement does not check them for overlap.
    fn summons_airborne(&self, _parameters: &Parameters) -> bool {
        false
    }
}
