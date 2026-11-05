// Ported from J/game/domain/magic/implement/spawn.
pub mod abstract_spawn_magic;
pub mod aqua_archer_magic;
pub mod arcane_infantry_magic;
pub mod bean_shooter_magic;
pub mod bomb_sprite_magic;
pub mod bubble_spirit_magic;
pub mod cloud_dragon_magic;
pub mod crater_carrier_magic;
pub mod dimension_toad_magic;
pub mod earth_call_magic;
pub mod electric_spearman_magic;
pub mod ember_spirit_swarm_magic;
pub mod evil_ent_magic;
pub mod fire_lord_spirit_magic;
pub mod fire_spirit_magic;
pub mod magma_spirit_magic;
pub mod mini_rock_swarm_magic;
pub mod rock_golem_magic;
pub mod rock_mage_magic;
pub mod sea_serpent_magic;
pub mod seed_spirit_swarm_magic;
pub mod spawn_boss_magic;
pub mod stone_gargoyle_magic;
pub mod storm_rider_magic;
pub mod storm_stag_magic;
pub mod thunder_bird_swarm_magic;
pub mod thunder_spirit_magic;
pub mod tornado_strike_magic;
pub mod tree_golem_magic;
pub mod vine_spirit_magic;
pub mod wall_golem_magic;
pub mod water_slime_swarm_magic;
pub mod wind_spirit_magic;
pub mod zap_mouse_magic;

pub use abstract_spawn_magic::AbstractSpawnMagic;

use std::sync::Arc;

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(registry: &mut MagicRegistry) {
    registry.register(
        "stone_gargoyle",
        Arc::new(stone_gargoyle_magic::STONE_GARGOYLE_MAGIC),
    );
    registry.register(
        "aqua_archer",
        Arc::new(aqua_archer_magic::AQUA_ARCHER_MAGIC),
    );
    registry.register(
        "bomb_sprite",
        Arc::new(bomb_sprite_magic::BOMB_SPRITE_MAGIC),
    );
    registry.register(
        "bubble_spirit",
        Arc::new(bubble_spirit_magic::BUBBLE_SPIRIT_MAGIC),
    );
    registry.register(
        "cloud_dragon",
        Arc::new(cloud_dragon_magic::CLOUD_DRAGON_MAGIC),
    );
    registry.register(
        "dimension_toad",
        Arc::new(dimension_toad_magic::DIMENSION_TOAD_MAGIC),
    );
    registry.register("earth_call", Arc::new(earth_call_magic::EarthCallMagic));
    registry.register(
        "ember_spirit_swarm",
        Arc::new(ember_spirit_swarm_magic::EMBER_SPIRIT_SWARM_MAGIC),
    );
    registry.register("evil_ent", Arc::new(evil_ent_magic::EVIL_ENT_MAGIC));
    registry.register(
        "fire_lord_spirit",
        Arc::new(fire_lord_spirit_magic::FIRE_LORD_SPIRIT_MAGIC),
    );
    registry.register(
        "fire_spirit",
        Arc::new(fire_spirit_magic::FIRE_SPIRIT_MAGIC),
    );
    registry.register(
        "magma_spirit",
        Arc::new(magma_spirit_magic::MAGMA_SPIRIT_MAGIC),
    );
    registry.register(
        "mini_rock_swarm",
        Arc::new(mini_rock_swarm_magic::MINI_ROCK_SWARM_MAGIC),
    );
    registry.register("rock_golem", Arc::new(rock_golem_magic::ROCK_GOLEM_MAGIC));
    registry.register("rock_mage", Arc::new(rock_mage_magic::ROCK_MAGE_MAGIC));
    registry.register(
        "sea_serpent",
        Arc::new(sea_serpent_magic::SEA_SERPENT_MAGIC),
    );
    registry.register(
        "seed_spirit_swarm",
        Arc::new(seed_spirit_swarm_magic::SEED_SPIRIT_SWARM_MAGIC),
    );
    registry.register(
        "storm_rider",
        Arc::new(storm_rider_magic::STORM_RIDER_MAGIC),
    );
    registry.register("storm_stag", Arc::new(storm_stag_magic::STORM_STAG_MAGIC));
    registry.register(
        "thunder_bird_swarm",
        Arc::new(thunder_bird_swarm_magic::THUNDER_BIRD_SWARM_MAGIC),
    );
    registry.register(
        "thunder_spirit",
        Arc::new(thunder_spirit_magic::THUNDER_SPIRIT_MAGIC),
    );
    registry.register(
        "tornado_strike",
        Arc::new(tornado_strike_magic::TORNADO_STRIKE_MAGIC),
    );
    registry.register("tree_golem", Arc::new(tree_golem_magic::TREE_GOLEM_MAGIC));
    registry.register(
        "vine_spirit",
        Arc::new(vine_spirit_magic::VINE_SPIRIT_MAGIC),
    );
    registry.register("wall_golem", Arc::new(wall_golem_magic::WALL_GOLEM_MAGIC));
    registry.register(
        "water_slime_swarm",
        Arc::new(water_slime_swarm_magic::WATER_SLIME_SWARM_MAGIC),
    );
    registry.register(
        "wind_spirit",
        Arc::new(wind_spirit_magic::WIND_SPIRIT_MAGIC),
    );
    registry.register("zap_mouse", Arc::new(zap_mouse_magic::ZAP_MOUSE_MAGIC));
    registry.register(
        "bean_shooter",
        Arc::new(bean_shooter_magic::BEAN_SHOOTER_MAGIC),
    );
    registry.register(
        "arcane_infantry",
        Arc::new(arcane_infantry_magic::ARCANE_INFANTRY_MAGIC),
    );
    registry.register(
        "electric_spearman",
        Arc::new(electric_spearman_magic::ELECTRIC_SPEARMAN_MAGIC),
    );
    registry.register(
        "crater_carrier",
        Arc::new(crater_carrier_magic::CRATER_CARRIER_MAGIC),
    );
}
