// Ported from J/game/domain/magic/implement/shoot. `AbstractShotMagic` sets the target on the
// object's `ShotTarget` component, which stands in for Java's `Shot` and every subclass of it.
pub mod abstract_shot_magic;
pub mod boulder_strike_magic;
pub mod chain_lightning_magic;
pub mod fire_shot_magic;
pub mod lightning_shot_magic;
pub mod rock_rolling_magic;
pub mod spirit_bomb_magic;
pub mod tidal_warhead_magic;
pub mod tide_call_magic;
pub mod vine_fan_magic;
pub mod vine_toss_magic;
pub mod water_shot_magic;
pub mod will_o_wisp_magic;
pub mod wind_blade_magic;

pub use abstract_shot_magic::AbstractShotMagic;

use std::sync::Arc;

use crate::game::domain::magic::magic_registry::MagicRegistry;

use crate::game::domain::magic::magic::Magic;

type ShotFactory = fn() -> Arc<dyn Magic>;

// 시전과 봇이 같은 등록 목록을 보고 사거리가 빠진 슛에만 기본값을 적용한다.
const RANGED_SHOTS: &[(&str, ShotFactory)] = &[
    ("boulder_strike", || {
        Arc::new(boulder_strike_magic::BoulderStrikeMagic)
    }),
    ("chain_lightning", || {
        Arc::new(chain_lightning_magic::ChainLightningMagic)
    }),
    ("fire_shot", || Arc::new(fire_shot_magic::FireShotMagic)),
    ("lightning_shot", || {
        Arc::new(lightning_shot_magic::LightningShotMagic)
    }),
    ("rock_rolling", || {
        Arc::new(rock_rolling_magic::RockRollingMagic)
    }),
    ("spirit_bomb", || {
        Arc::new(spirit_bomb_magic::SpiritBombMagic)
    }),
    ("tidal_warhead", || {
        Arc::new(tidal_warhead_magic::TidalWarheadMagic)
    }),
    ("tide_call", || Arc::new(tide_call_magic::TideCallMagic)),
    ("water_shot", || Arc::new(water_shot_magic::WaterShotMagic)),
    ("will_o_wisp", || {
        Arc::new(will_o_wisp_magic::WillOWispMagic)
    }),
    ("wind_blade", || Arc::new(wind_blade_magic::WindBladeMagic)),
];

pub(crate) fn is_ranged_shot(name: &str) -> bool {
    RANGED_SHOTS.iter().any(|&(magic, _)| magic == name)
}

pub fn register(registry: &mut MagicRegistry) {
    for &(name, create) in RANGED_SHOTS {
        registry.register(name, create());
    }
    registry.register(
        "vine_fan",
        Arc::new(vine_fan_magic::VineFanMagic::new(
            vine_toss_magic::VineTossMagic,
        )),
    );
    registry.register("vine_toss", Arc::new(vine_toss_magic::VineTossMagic));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_every_shoot_magic_under_its_java_bean_name() {
        let mut registry = MagicRegistry::new();
        register(&mut registry);

        let mut names: Vec<_> = registry.bean_names().collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "boulder_strike",
                "chain_lightning",
                "fire_shot",
                "lightning_shot",
                "rock_rolling",
                "spirit_bomb",
                "tidal_warhead",
                "tide_call",
                "vine_fan",
                "vine_toss",
                "water_shot",
                "will_o_wisp",
                "wind_blade",
            ]
        );
    }
}
