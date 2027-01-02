use crate::core::Url;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Person {
    /// Wikidata's number, "Q43416".
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Url>,
    /// "Canadian actor (born 1964)"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
}
