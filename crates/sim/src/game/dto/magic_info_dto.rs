use serde::{Deserialize, Serialize};

use crate::game::domain::magic::element_type::ElementType;

/// One row of the magics table. A card is a magic now, so there is no card list to carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MagicInfoDto {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub element: Option<ElementType>,
}
