//! What nearly everyone likes.

use crate::home::Dice;
use pplay_base::places;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// What nearly everyone likes, for someone of whom nothing is known yet: sixty films and sixty series of twelve kinds each, chosen by hand.
#[derive(Deserialize, Default)]
#[serde(transparent)]
pub struct TasteStart {
    /// The ids of each kind, by "movie" and "series". The names in it are only for whoever reads the file.
    kinds: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
}

impl TasteStart {
    pub fn shared() -> &'static TasteStart {
        static SHARED: OnceLock<TasteStart> = OnceLock::new();
        SHARED.get_or_init(|| TasteStart::new(&places::resource("TasteStart.json").unwrap_or_default()))
    }

    pub fn new(file: &[u8]) -> TasteStart { serde_json::from_slice(file).unwrap_or_default() }

    /// One of each kind before there is a second one of any, in another order each day.
    pub fn ids(&self, r#type: &str, day: &str) -> Vec<&str> {
        let mut dice = Dice::new(&format!("{day}/start/{}", r#type));
        let mut kinds: Vec<Vec<&str>> = self.kinds.get(r#type).into_iter().flat_map(BTreeMap::values).map(|ids| {
            let mut ids: Vec<&str> = ids.keys().map(String::as_str).collect();
            dice.shuffle(&mut ids);
            ids
        }).collect();
        dice.shuffle(&mut kinds);
        let most = kinds.iter().map(Vec::len).max().unwrap_or(0);
        (0..most).flat_map(|place| kinds.iter().filter_map(move |ids| ids.get(place).copied())).collect()
    }
}
