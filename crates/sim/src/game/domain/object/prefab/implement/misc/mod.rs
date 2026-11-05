// Ported from J/game/domain/object/prefab/implement/misc.
pub mod aqua_archer_prefab_initializer;
pub mod arcane_infantry_prefab_initializer;
pub mod bubble_spirit_prefab_initializer;
pub mod chain_lightning_prefab_initializer;
pub mod chicken_commando_prefab_initializer;
pub mod crater_carrier_prefab_initializer;
pub mod dimension_toad_prefab_initializer;
pub mod electric_spearman_prefab_initializer;
pub mod fire_child_spirit_prefab_initializer;
pub mod fire_lord_spirit_prefab_initializer;
pub mod fire_spirit_prefab_initializer;
pub mod fire_tadpole_prefab_initializer;
pub mod ground_cannon_prefab_initializer;
pub mod ground_tower_prefab_initializer;
pub mod healing_totem_prefab_initializer;
pub mod lightning_tadpole_prefab_initializer;
pub mod magma_spirit_prefab_initializer;
pub mod mana_well_prefab_initializer;
pub mod meteor_shower_prefab_initializer;
pub mod player_prefab_initializer;
pub mod rock_golem_prefab_initializer;
pub mod rock_mage_prefab_initializer;
pub mod sand_storm_prefab_initializer;
pub mod stone_gargoyle_prefab_initializer;
pub mod storm_rider_prefab_initializer;
#[cfg(test)]
pub(crate) mod test_support;
pub mod third;
pub mod thunder_spirit_prefab_initializer;
pub mod tide_call_prefab_initializer;
pub mod tornado_strike_prefab_initializer;
pub mod towerback_prefab_initializer;
pub mod vine_colony_prefab_initializer;
pub mod wall_golem_prefab_initializer;
pub mod wall_prefab_initializer;
pub mod will_o_wisp_prefab_initializer;

use std::sync::Arc;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

pub fn register(provider: &mut PrefabProvider) {
    provider.register(
        "stone_gargoyle_prefab",
        Arc::new(stone_gargoyle_prefab_initializer::StoneGargoylePrefabInitializer),
    );
    third::register(provider);
    provider.register(
        "wall_prefab",
        Arc::new(wall_prefab_initializer::WallPrefabInitializer),
    );
    provider.register(
        "aqua_archer_prefab",
        Arc::new(aqua_archer_prefab_initializer::AquaArcherPrefabInitializer),
    );
    provider.register(
        "arcane_infantry_prefab",
        Arc::new(arcane_infantry_prefab_initializer::ArcaneInfantryPrefabInitializer),
    );
    provider.register(
        "electric_spearman_prefab",
        Arc::new(electric_spearman_prefab_initializer::ElectricSpearmanPrefabInitializer),
    );
    provider.register(
        "crater_carrier_prefab",
        Arc::new(crater_carrier_prefab_initializer::CraterCarrierPrefabInitializer),
    );
    provider.register(
        "bubble_spirit_prefab",
        Arc::new(bubble_spirit_prefab_initializer::BubbleSpiritPrefabInitializer),
    );
    provider.register(
        "chain_lightning_prefab",
        Arc::new(chain_lightning_prefab_initializer::ChainLightningPrefabInitializer),
    );
    provider.register(
        "chicken_commando_prefab",
        Arc::new(chicken_commando_prefab_initializer::ChickenCommandoPrefabInitializer),
    );
    provider.register(
        "dimension_toad_prefab",
        Arc::new(dimension_toad_prefab_initializer::DimensionToadPrefabInitializer),
    );
    provider.register(
        "fire_child_spirit_prefab",
        Arc::new(fire_child_spirit_prefab_initializer::FireChildSpiritPrefabInitializer),
    );
    provider.register(
        "fire_lord_spirit_prefab",
        Arc::new(fire_lord_spirit_prefab_initializer::FireLordSpiritPrefabInitializer),
    );
    provider.register(
        "fire_spirit_prefab",
        Arc::new(fire_spirit_prefab_initializer::FireSpiritPrefabInitializer),
    );
    provider.register(
        "fire_tadpole_prefab",
        Arc::new(fire_tadpole_prefab_initializer::FireTadpolePrefabInitializer),
    );
    provider.register(
        "ground_cannon_prefab",
        Arc::new(ground_cannon_prefab_initializer::GroundCannonPrefabInitializer),
    );
    provider.register(
        "ground_tower_prefab",
        Arc::new(ground_tower_prefab_initializer::GroundTowerPrefabInitializer),
    );
    provider.register(
        "healing_totem_prefab",
        Arc::new(healing_totem_prefab_initializer::HealingTotemPrefabInitializer),
    );
    provider.register(
        "lightning_tadpole_prefab",
        Arc::new(lightning_tadpole_prefab_initializer::LightningTadpolePrefabInitializer),
    );
    provider.register(
        "magma_spirit_prefab",
        Arc::new(magma_spirit_prefab_initializer::MagmaSpiritPrefabInitializer),
    );
    provider.register(
        "mana_well_prefab",
        Arc::new(mana_well_prefab_initializer::ManaWellPrefabInitializer),
    );
    provider.register(
        "meteor_shower_prefab",
        Arc::new(meteor_shower_prefab_initializer::MeteorShowerPrefabInitializer),
    );
    provider.register(
        "player_prefab",
        Arc::new(player_prefab_initializer::PlayerPrefabInitializer),
    );
    provider.register(
        "rock_golem_prefab",
        Arc::new(rock_golem_prefab_initializer::RockGolemPrefabInitializer),
    );
    provider.register(
        "rock_mage_prefab",
        Arc::new(rock_mage_prefab_initializer::RockMagePrefabInitializer),
    );
    provider.register(
        "sand_storm_prefab",
        Arc::new(sand_storm_prefab_initializer::SandStormPrefabInitializer),
    );
    provider.register(
        "storm_rider_prefab",
        Arc::new(storm_rider_prefab_initializer::StormRiderPrefabInitializer),
    );
    provider.register(
        "thunder_spirit_prefab",
        Arc::new(thunder_spirit_prefab_initializer::ThunderSpiritPrefabInitializer),
    );
    provider.register(
        "tide_call_prefab",
        Arc::new(tide_call_prefab_initializer::TideCallPrefabInitializer),
    );
    provider.register(
        "tornado_strike_prefab",
        Arc::new(tornado_strike_prefab_initializer::TornadoStrikePrefabInitializer),
    );
    provider.register(
        "towerback_prefab",
        Arc::new(towerback_prefab_initializer::TowerbackPrefabInitializer),
    );
    provider.register(
        "vine_colony_prefab",
        Arc::new(vine_colony_prefab_initializer::VineColonyPrefabInitializer),
    );
    provider.register(
        "wall_golem_prefab",
        Arc::new(wall_golem_prefab_initializer::WallGolemPrefabInitializer),
    );
    provider.register(
        "will_o_wisp_prefab",
        Arc::new(will_o_wisp_prefab_initializer::WillOWispPrefabInitializer),
    );
}
