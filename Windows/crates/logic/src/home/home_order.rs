//! How the viewer wants Home.

use super::Row;
use pplay_base::Settings;
use pplay_base::tidy::Saved;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

/// How the viewer wants Home: the order of the add-ons' rows, those that they don't want there, and what else it shows. Saved on
/// this device.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeOrder {
    /// Empty for the usual order.
    pub ids: Vec<String>,
    pub hidden: FxHashSet<String>,
    /// The large card at the top has something new, instead of what the viewer was watching.
    pub leads_with_new: bool,
    /// What waits in the library has a row.
    pub shows_library: bool,
    /// The next episodes of the viewer's series have a row.
    pub shows_coming: bool,
    /// PPlay adds rows of its own between and below those of the add-ons.
    pub shows_made: bool,
}

impl Default for HomeOrder {
    fn default() -> HomeOrder {
        HomeOrder { ids: Vec::new(), hidden: FxHashSet::default(), leads_with_new: false, shows_library: true, shows_coming: true, shows_made: true }
    }
}

impl HomeOrder {
    pub const KEY: &'static str = "HomeRows";

    pub fn is_usual(&self) -> bool { *self == HomeOrder::default() }
    pub fn has_usual_rows(&self) -> bool { self.ids.is_empty() && self.hidden.is_empty() }

    pub fn saved() -> HomeOrder {
        let example = HomeOrder { ids: vec!["row".into()], hidden: std::iter::once("row".into()).collect(), ..HomeOrder::default() };
        Saved::read(Settings::data(HomeOrder::KEY).as_deref(), &example, &[]).unwrap_or_default()
    }

    pub fn save(&self) { if self.is_usual() { Settings::remove(HomeOrder::KEY) } else { Settings::set_json(HomeOrder::KEY, self) } }

    /// A row that is new since then comes after the one it usually comes after.
    pub fn sorted(&self, usual: Vec<Row>) -> Vec<Row> {
        if self.ids.is_empty() { return usual }
        let mut place: FxHashMap<&str, usize> = FxHashMap::default();
        for (at, id) in self.ids.iter().enumerate() { place.entry(id).or_insert(at); }
        let mut rows: Vec<Row> = usual.iter().filter(|row| place.contains_key(row.id.as_str())).cloned().collect();
        rows.sort_by_key(|row| place[row.id.as_str()]);
        for (at, row) in usual.iter().enumerate() {
            if place.contains_key(row.id.as_str()) { continue }
            let before = at.checked_sub(1).and_then(|before| rows.iter().position(|row| row.id == usual[before].id));
            rows.insert(before.map_or(0, |before| before + 1), row.clone());
        }
        rows
    }

    pub fn shown(&self, usual: Vec<Row>) -> Vec<Row> {
        let mut rows = self.sorted(usual);
        if !self.hidden.is_empty() { rows.retain(|row| !self.hidden.contains(&row.id)) }
        rows
    }

    /// - `place`: where it is afterwards.
    pub fn move_row(&mut self, id: &str, place: usize, usual: Vec<Row>) {
        let mut all: Vec<String> = self.sorted(usual).into_iter().map(|row| row.id).collect();
        let Some(from) = all.iter().position(|one| one == id).filter(|_| place < all.len()) else { return };
        let moved = all.remove(from);
        all.insert(place, moved);
        // Those of an add-on that isn't there right now keep their place in case it comes back.
        let gone: Vec<String> = self.ids.drain(..).filter(|id| !all.contains(id)).collect();
        all.extend(gone);
        self.ids = all;
    }
}
