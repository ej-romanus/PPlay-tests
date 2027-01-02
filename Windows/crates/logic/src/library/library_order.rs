//! The orders that the library can have.

use crate::core::KeptTitle;
use crate::languages::standard_compare;
use crate::search::SearchName;
use pplay_base::{Settings, blocking, kept_enum, tr_str};
use std::cmp::Ordering;
use std::sync::Arc;

kept_enum!(
    /// The orders that the library can have. The core has the first one, and forgets which was chosen. The others are made here, out of the whole
    /// library, so that the same titles always come out the same.
    pub enum LibraryOrder { LastWatched = "lastWatched", Added = "added", Name = "name", NameReversed = "nameReversed", TimesWatched = "timesWatched" }
);

impl LibraryOrder {
    /// Saved on this device.
    pub const KEY: &'static str = "LibraryOrder";

    pub fn saved() -> LibraryOrder { Settings::text(LibraryOrder::KEY).and_then(|order| LibraryOrder::from_raw(&order)).unwrap_or(LibraryOrder::LastWatched) }

    pub fn words(self) -> &'static str {
        match self {
            LibraryOrder::LastWatched => tr_str!("Last watched"),
            LibraryOrder::Added => tr_str!("Recently added"),
            LibraryOrder::Name => tr_str!("A to Z"),
            LibraryOrder::NameReversed => tr_str!("Z to A"),
            LibraryOrder::TimesWatched => tr_str!("Most watched"),
        }
    }

    /// - `titles`: all of them in the core's order, the last watched first.
    pub fn sorted(self, titles: &[KeptTitle]) -> Vec<KeptTitle> {
        let mut places: Vec<u32> = (0..titles.len() as u32).collect();
        let at = |place: &u32| &titles[*place as usize];
        match self {
            LibraryOrder::LastWatched => {}
            LibraryOrder::Added => places.sort_by(|one, other| {
                let (one, other) = (at(one), at(other));
                other.added.unwrap_or(0.0).total_cmp(&one.added.unwrap_or(0.0)).then_with(|| one.id.cmp(&other.id))
            }),
            LibraryOrder::Name | LibraryOrder::NameReversed => {
                // "The Glass Regent" stands under G.
                let names: Vec<String> = titles
                    .iter()
                    .map(|title| Some(SearchName::new(&title.name).for_order()).filter(|name| !name.is_empty()).unwrap_or_else(|| title.name.clone()))
                    .collect();
                let order = |one: &u32, other: &u32| -> Ordering {
                    standard_compare(&names[*one as usize], &names[*other as usize]).then_with(|| at(one).id.cmp(&at(other).id))
                };
                places.sort_by(order);
                if self == LibraryOrder::NameReversed { places.reverse() }
            }
            LibraryOrder::TimesWatched => places.sort_by_key(|place| std::cmp::Reverse(at(place).times.unwrap_or(0))),
        }
        places.iter().map(|place| at(place).clone()).collect()
    }

    /// There can be thousands of them, so this is done out of the way.
    pub async fn sort(self, titles: Arc<Vec<KeptTitle>>) -> Arc<Vec<KeptTitle>> {
        if self == LibraryOrder::LastWatched { return titles }
        blocking(move || Arc::new(self.sorted(&titles))).await
    }
}
