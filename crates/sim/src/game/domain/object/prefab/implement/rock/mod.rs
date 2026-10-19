// Ported from J/game/domain/object/prefab/implement/rock.
pub mod boulder_strike_prefab_initializer;
pub mod earth_call_prefab_initializer;
pub mod medium_rock_remnant_prefab_initializer;
pub mod mini_rock_prefab_initializer;
pub mod rock_remnant_prefab_initializer;
pub mod rock_rolling_prefab_initializer;
pub mod rock_slime_prefab_initializer;
pub mod rock_summon_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "rock_remnant_prefab",
        Arc::new(rock_remnant_prefab_initializer::RockRemnantPrefabInitializer),
    );
    provider.register(
        "rock_summon_prefab",
        Arc::new(rock_summon_prefab_initializer::RockSummonPrefabInitializer),
    );
    provider.register(
        "rock_slime_prefab",
        Arc::new(rock_slime_prefab_initializer::RockSlimePrefabInitializer),
    );
    provider.register(
        "medium_rock_remnant_prefab",
        Arc::new(medium_rock_remnant_prefab_initializer::MediumRockRemnantPrefabInitializer),
    );
    provider.register(
        "rock_rolling_prefab",
        Arc::new(rock_rolling_prefab_initializer::RockRollingPrefabInitializer),
    );
    provider.register(
        "mini_rock_prefab",
        Arc::new(mini_rock_prefab_initializer::MiniRockPrefabInitializer),
    );
    provider.register(
        "earth_call_prefab",
        Arc::new(earth_call_prefab_initializer::EarthCallPrefabInitializer),
    );
    provider.register(
        "boulder_strike_prefab",
        Arc::new(boulder_strike_prefab_initializer::BoulderStrikePrefabInitializer),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_every_rock_prefab_under_its_java_bean_name() {
        let mut provider = PrefabProvider::new();
        register(&mut provider);

        use crate::game::domain::object::prefab::prefab_type::PrefabType as P;
        for prefab_type in [
            P::RockRemnant,
            P::RockSummon,
            P::RockSlime,
            P::MediumRockRemnant,
            P::RockRolling,
            P::MiniRock,
            P::EarthCall,
            P::BoulderStrike,
        ] {
            assert!(provider.contains(prefab_type), "{prefab_type:?}");
        }
    }
}
