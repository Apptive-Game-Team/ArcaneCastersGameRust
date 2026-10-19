//! The misc part of `ElectricDeathEnergyPrefabAllowlistTest` and `RockDeathRemnantPrefabAllowlistTest`.
//! The Java tests also list initializers of other packages (`build`, `lightning`, `pve`, `rock`,
//! ...); those belong to the tests of their own packages.

use super::dimension_toad_prefab_initializer::DimensionToadPrefabInitializer;
use super::ground_cannon_prefab_initializer::GroundCannonPrefabInitializer;
use super::ground_tower_prefab_initializer::GroundTowerPrefabInitializer;
use super::lightning_tadpole_prefab_initializer::LightningTadpolePrefabInitializer;
use super::magma_spirit_prefab_initializer::MagmaSpiritPrefabInitializer;
use super::mana_well_prefab_initializer::ManaWellPrefabInitializer;
use super::rock_golem_prefab_initializer::RockGolemPrefabInitializer;
use super::rock_mage_prefab_initializer::RockMagePrefabInitializer;
use super::storm_rider_prefab_initializer::StormRiderPrefabInitializer;
use super::test_support::{
    context_with, every_parameter, first_component, has_component, initialized,
};
use super::third::thunder_bird_prefab_initializer::ThunderBirdPrefabInitializer;
use super::thunder_spirit_prefab_initializer::ThunderSpiritPrefabInitializer;
use super::towerback_prefab_initializer::TowerbackPrefabInitializer;
use super::wall_golem_prefab_initializer::WallGolemPrefabInitializer;
use crate::game::domain::object::component::combat_death_listener::CombatDeathListener;
use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

fn has_electric_death_energy(object: GameObjectKey, initializer: &dyn PrefabInitializer) -> bool {
    let context = context_with(every_parameter(object));
    let game_object = initialized(&context, initializer);
    has_component::<ElectricDeathEnergy>(&game_object)
}

#[test]
fn attaches_electric_death_energy_only_to_the_lightning_creature_allowlist() {
    let eligible: [(GameObjectKey, &dyn PrefabInitializer, &str); 4] = [
        (
            GameObjectKey::LightningTadpole,
            &LightningTadpolePrefabInitializer,
            "LightningTadpole",
        ),
        (
            GameObjectKey::ThunderSpirit,
            &ThunderSpiritPrefabInitializer,
            "ThunderSpirit",
        ),
        (
            GameObjectKey::ThunderBird,
            &ThunderBirdPrefabInitializer,
            "ThunderBird",
        ),
        (
            GameObjectKey::StormRider,
            &StormRiderPrefabInitializer,
            "StormRider",
        ),
    ];
    let excluded: [(GameObjectKey, &dyn PrefabInitializer, &str); 2] = [
        (
            GameObjectKey::ManaWell,
            &ManaWellPrefabInitializer,
            "ManaWell",
        ),
        (
            GameObjectKey::DimensionToad,
            &DimensionToadPrefabInitializer,
            "DimensionToad",
        ),
    ];
    for (key, initializer, name) in eligible {
        assert!(has_electric_death_energy(key, initializer), "{name}");
    }
    for (key, initializer, name) in excluded {
        assert!(!has_electric_death_energy(key, initializer), "{name}");
    }
}

fn has_rock_death_remnant(object: GameObjectKey, initializer: &dyn PrefabInitializer) -> bool {
    let context = context_with(every_parameter(object));
    let game_object = initialized(&context, initializer);
    has_component::<RockDeathRemnant>(&game_object)
}

/// Kills the object in combat and returns the type of the first object the context created.
fn remnant_type_after_combat_death(
    object: GameObjectKey,
    initializer: &dyn PrefabInitializer,
) -> PrefabType {
    let context = context_with(every_parameter(object));
    let game_object = initialized(&context, initializer);
    let remnant = first_component::<RockDeathRemnant>(&game_object).expect("has a remnant");
    let before = context.get_game_session_data().game_objects_to_add_len();

    remnant.on_combat_death();

    assert_eq!(
        context.get_game_session_data().game_objects_to_add_len(),
        before + 1
    );
    context
        .get_game_session_data()
        .game_objects_to_add_snapshot()
        .last()
        .expect("a remnant was created")
        .get_type()
}

#[test]
fn attaches_configured_remnant_sizes_only_to_eligible_rock_summons_and_buildings() {
    let medium: [(GameObjectKey, &dyn PrefabInitializer); 2] = [
        (GameObjectKey::WallGolem, &WallGolemPrefabInitializer),
        (GameObjectKey::MagmaSpirit, &MagmaSpiritPrefabInitializer),
    ];
    let small: [(GameObjectKey, &dyn PrefabInitializer); 3] = [
        (GameObjectKey::RockGolem, &RockGolemPrefabInitializer),
        (GameObjectKey::GroundCannon, &GroundCannonPrefabInitializer),
        (GameObjectKey::GroundTower, &GroundTowerPrefabInitializer),
    ];
    let excluded: [(GameObjectKey, &dyn PrefabInitializer); 2] = [
        (GameObjectKey::RockMage, &RockMagePrefabInitializer),
        (GameObjectKey::Towerback, &TowerbackPrefabInitializer),
    ];
    for (key, initializer) in medium {
        assert_eq!(
            remnant_type_after_combat_death(key, initializer),
            PrefabType::MediumRockRemnant,
            "{key:?}"
        );
    }
    for (key, initializer) in small {
        assert_eq!(
            remnant_type_after_combat_death(key, initializer),
            PrefabType::RockRemnant,
            "{key:?}"
        );
    }
    for (key, initializer) in excluded {
        assert!(!has_rock_death_remnant(key, initializer), "{key:?}");
    }
}

#[test]
fn every_misc_prefab_type_has_its_initializer_registered_under_the_java_bean_name() {
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

    let provider = PrefabProvider::standard();
    for prefab_type in [
        PrefabType::AquaArcher,
        PrefabType::BubbleSpirit,
        PrefabType::ChainLightning,
        PrefabType::ChickenCommando,
        PrefabType::DimensionToad,
        PrefabType::FireChildSpirit,
        PrefabType::FireLordSpirit,
        PrefabType::FireSpirit,
        PrefabType::FireTadpole,
        PrefabType::GroundCannon,
        PrefabType::GroundTower,
        PrefabType::HealingTotem,
        PrefabType::LightningTadpole,
        PrefabType::MagmaSpirit,
        PrefabType::ManaWell,
        PrefabType::MeteorShower,
        PrefabType::Player,
        PrefabType::RockGolem,
        PrefabType::RockMage,
        PrefabType::SandStorm,
        PrefabType::StormRider,
        PrefabType::ThunderSpirit,
        PrefabType::TideCall,
        PrefabType::TornadoStrike,
        PrefabType::Towerback,
        PrefabType::VineColony,
        PrefabType::Wall,
        PrefabType::WallGolem,
        PrefabType::WillOWisp,
        PrefabType::CloudDragon,
        PrefabType::EvilEnt,
        PrefabType::ThunderBird,
        PrefabType::TreeGolem,
        PrefabType::VineSpirit,
    ] {
        let initializer = provider
            .get(prefab_type)
            .unwrap_or_else(|| panic!("{prefab_type:?} has no initializer"));
        assert_eq!(initializer.prefab_type(), prefab_type);
    }
}
