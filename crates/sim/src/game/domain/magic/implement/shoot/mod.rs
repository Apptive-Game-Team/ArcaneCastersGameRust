// Ported from J/game/domain/magic/implement/shoot. `AbstractShotMagic` sets the target on the
// object's `Shot` component, so it lands with that component.

use crate::game::domain::magic::magic_registry::MagicRegistry;

pub fn register(_registry: &mut MagicRegistry) {}
