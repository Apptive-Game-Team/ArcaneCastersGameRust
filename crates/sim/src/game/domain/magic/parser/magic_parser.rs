//! Port of `J/game/domain/magic/parser/MagicParser.java`.

use std::collections::HashSet;
use std::sync::Arc;

use crate::game::domain::magic::magic::BoundMagic;

pub trait MagicParser {
    /// Resolves one magic card the player is holding, and refuses it when the player does not own
    /// it. `owned_magic_ids` is read when the session is created, so this never touches the
    /// database.
    fn parse_magic(
        &self,
        user_id: i64,
        magic_id: i64,
        owned_magic_ids: &HashSet<i64>,
    ) -> Option<Arc<BoundMagic>>;
}
