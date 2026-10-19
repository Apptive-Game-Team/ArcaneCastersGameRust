use serde::{Deserialize, Serialize};

/// Sent to the client to announce cards. Each entry is one `magics.id`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardInfoDto {
    pub added: Vec<i64>,
}

impl CardInfoDto {
    pub fn new(added: Vec<i64>) -> Self {
        Self { added }
    }

    pub fn add_card(&mut self, magic_id: i64) {
        self.added.push(magic_id);
    }
}
