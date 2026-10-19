//! Port of `J/game/domain/object/component/effect/StatusEffectKey.java`.

/// Names a status effect on one object, so a receiver can find the one it applied before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusEffectKey {
    Default,
    BurnReceive,
    WetReceive,
    ShockReceive,
    ShockOverloadReceive,
    SnaredReceive,
    KnockbackReceive,
    DotHealNatureWithWaterField,
    DotHealNatureField,
    DotDealBurn,
    DotSandStorm,
    FrenzyReceive,
    InspiredReceive,
    PanicReceive,
    BubbleReceive,
    OverchargeReceive,
    TrapStunReceive,
}
