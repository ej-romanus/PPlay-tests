//! Where the pictures of well-known titles are.

use crate::core::Url;
use crate::people::Wikidata;

/// Where Cinemeta, which every account has, keeps the pictures of whatever IMDb numbers.
/// - `kind`: "poster", "background" or "logo".
pub fn usual(kind: &str, id: &str) -> Option<Url> {
    if !Wikidata::is_title(id) { return None }
    Url::parse(&format!("https://images.metahub.space/{kind}/medium/{id}/img")).ok()
}
