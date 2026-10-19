//! Port of `J/game/domain/object/component/effect/EffectApplyPolicy.java`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectApplyPolicy {
    Ignore,
    RefreshDuration,
    ExtendDuration,
}
