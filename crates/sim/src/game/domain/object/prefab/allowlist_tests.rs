//! Port of `ElectricDeathEnergyPrefabAllowlistTest` and `RockDeathRemnantPrefabAllowlistTest`,
//! covering every initializer the Java tests list, across all families. Java builds each object
//! against a mocked `GameContext` and a mocked `Parameters` that answers 0; here the context holds
//! a table with every parameter row set to 1.0, since a real table throws for a missing row.

use std::rc::Rc;
use std::sync::Arc;

use crate::game::domain::object::component::combat_death_listener::CombatDeathListener;
use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::{MapParameterSource, Parameters};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

fn context() -> Rc<GameContext> {
    let mut source = MapParameterSource::new();
    for object in GameObjectKey::VALUES {
        for parameter in ParameterKey::VALUES {
            source.insert(object.db_name(), parameter.db_name(), 1.0);
        }
    }
    GameContext::for_test_with(
        Parameters::new(Arc::new(source)),
        Arc::new(PrefabProvider::standard()),
    )
}

fn initialized(context: &GameContext, initializer: &dyn PrefabInitializer) -> GameObjectRef {
    let game_object = GameObject::new_detached(
        Master::LeftPlayer,
        initializer.prefab_type(),
        Vector3::ZERO,
        context,
    );
    initializer.initialize(&game_object);
    game_object
}

/// Among the active components and the ones queued by `addComponent`.
fn first_component<T: 'static>(game_object: &GameObject) -> Option<Rc<T>> {
    game_object.get_component::<T>().or_else(|| {
        game_object
            .get_components_to_add_of::<T>()
            .into_iter()
            .next()
    })
}

fn electric_eligible() -> Vec<Box<dyn PrefabInitializer>> {
    vec![
        Box::new(crate::game::domain::object::prefab::implement::misc::electric_spearman_prefab_initializer::ElectricSpearmanPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::lightning::electric_slime_prefab_initializer::ElectricSlimePrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::lightning::zap_mouse_prefab_initializer::ZapMousePrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::lightning_tadpole_prefab_initializer::LightningTadpolePrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::pve::pve_lightning_tadpole_prefab_initializer::PveLightningTadpolePrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::thunder_spirit_prefab_initializer::ThunderSpiritPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::third::thunder_bird_prefab_initializer::ThunderBirdPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::storm_rider_prefab_initializer::StormRiderPrefabInitializer),
    ]
}

fn electric_excluded() -> Vec<Box<dyn PrefabInitializer>> {
    vec![
        Box::new(crate::game::domain::object::prefab::implement::build::electric_tower_prefab_initializer::ElectricTowerPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::lightning::electric_summon_prefab_initializer::ElectricSummonPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::mana_well_prefab_initializer::ManaWellPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::dimension_toad_prefab_initializer::DimensionToadPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::pve::pve_dimension_toad_prefab_initializer::PveDimensionToadPrefabInitializer),
    ]
}

fn medium_remnant_sources() -> Vec<Box<dyn PrefabInitializer>> {
    vec![
        Box::new(crate::game::domain::object::prefab::implement::misc::wall_golem_prefab_initializer::WallGolemPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::magma_spirit_prefab_initializer::MagmaSpiritPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::build::titan_remnant_prefab_initializer::TitanRemnantPrefabInitializer),
    ]
}

fn small_remnant_sources() -> Vec<Box<dyn PrefabInitializer>> {
    vec![
        Box::new(crate::game::domain::object::prefab::implement::misc::crater_carrier_prefab_initializer::CraterCarrierPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::rock_golem_prefab_initializer::RockGolemPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::ground_cannon_prefab_initializer::GroundCannonPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::ground_tower_prefab_initializer::GroundTowerPrefabInitializer),
    ]
}

fn remnant_excluded() -> Vec<Box<dyn PrefabInitializer>> {
    vec![
        Box::new(crate::game::domain::object::prefab::implement::misc::rock_mage_prefab_initializer::RockMagePrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::rock::rock_slime_prefab_initializer::RockSlimePrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::rock::mini_rock_prefab_initializer::MiniRockPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::drop::rock_drop_prefab_initializer::RockDropPrefabInitializer::new()),
        Box::new(crate::game::domain::object::prefab::implement::build::rock_turret_prefab_initializer::RockTurretPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::build::dragon_tower_prefab_initializer::DragonTowerPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::build::electric_tower_prefab_initializer::ElectricTowerPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::misc::towerback_prefab_initializer::TowerbackPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::rock::rock_remnant_prefab_initializer::RockRemnantPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::rock::rock_summon_prefab_initializer::RockSummonPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::rock::rock_rolling_prefab_initializer::RockRollingPrefabInitializer),
        Box::new(crate::game::domain::object::prefab::implement::explode::rock_explode_prefab_initializer::RockExplodePrefabInitializer::new()),
        Box::new(crate::game::domain::object::prefab::implement::rune::rock_rune_prefab_initializer::RockRunePrefabInitializer::new()),
    ]
}

#[test]
fn electric_death_energy_attaches_only_to_the_lightning_creature_allowlist() {
    let context = context();
    for initializer in electric_eligible() {
        let object = initialized(&context, initializer.as_ref());
        assert!(
            first_component::<ElectricDeathEnergy>(&object).is_some(),
            "{:?}",
            initializer.prefab_type()
        );
    }
    for initializer in electric_excluded() {
        let object = initialized(&context, initializer.as_ref());
        assert!(
            first_component::<ElectricDeathEnergy>(&object).is_none(),
            "{:?}",
            initializer.prefab_type()
        );
    }
}

/// Kills the object in combat and returns the type of the object the context created.
fn assert_creates_rock_remnant(initializer: &dyn PrefabInitializer, expected: PrefabType) {
    let context = context();
    let object = initialized(&context, initializer);
    let remnant = first_component::<RockDeathRemnant>(&object).expect("has a remnant");
    let before = context.get_game_session_data().game_objects_to_add_len();

    remnant.on_combat_death();

    assert_eq!(
        context.get_game_session_data().game_objects_to_add_len(),
        before + 1,
        "{:?}",
        initializer.prefab_type()
    );
    let created = context
        .get_game_session_data()
        .game_objects_to_add_snapshot()
        .last()
        .expect("a remnant was created")
        .get_type();
    assert_eq!(created, expected, "{:?}", initializer.prefab_type());
}

#[test]
fn rock_death_remnant_attaches_configured_sizes_only_to_eligible_rock_summons_and_buildings() {
    for initializer in medium_remnant_sources() {
        assert_creates_rock_remnant(initializer.as_ref(), PrefabType::MediumRockRemnant);
    }
    for initializer in small_remnant_sources() {
        assert_creates_rock_remnant(initializer.as_ref(), PrefabType::RockRemnant);
    }
    let context = context();
    for initializer in remnant_excluded() {
        let object = initialized(&context, initializer.as_ref());
        assert!(
            first_component::<RockDeathRemnant>(&object).is_none(),
            "{:?}",
            initializer.prefab_type()
        );
    }
}

#[test]
fn every_misc_prefab_type_has_its_initializer_registered_under_the_java_bean_name() {
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

    let provider = PrefabProvider::standard();
    for prefab_type in [
        PrefabType::AquaArcher,
        PrefabType::ArcaneInfantry,
        PrefabType::ElectricSpearman,
        PrefabType::CraterCarrier,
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
