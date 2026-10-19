use serde::{Deserialize, Serialize};

/// Body of `GET /api/server/magic-previews`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewCatalog {
    pub status: Option<String>,
    pub revision: Option<String>,
    pub magics: Option<Vec<Entry>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: Option<String>,
    pub hash: Option<String>,
    pub bytes: i32,
    pub available: bool,
}
