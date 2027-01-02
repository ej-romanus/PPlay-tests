//! What the viewer likes, and what goes with it.

mod mood;
#[allow(clippy::module_inception)]
mod taste;
mod taste_keeper;
mod taste_start;
mod taste_table;

pub use mood::Mood;
pub use taste::{Scored, Sign, Taste, TasteOrder};
pub(crate) use taste::in_order;
pub use taste_keeper::{Lately, PicksRest, TasteKeeper};
pub use taste_start::TasteStart;
pub use taste_table::{TasteEntry, TastePlace, TasteTable};

#[cfg(test)]
mod tests;
