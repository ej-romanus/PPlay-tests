//! What the viewer has watched, by years.

mod kept_year;
mod past_page;
mod past_words;
mod year;
mod year_page;
mod year_wall;
mod years;

pub use kept_year::KeptYear;
pub use past_page::{PastPage, PastShown};
pub use past_words::{Figure, PastMonth, PastWords};
pub use year::{Year, YearPart, YearTitle};
pub use year_page::{YearPage, YearRoom};
pub use year_wall::{YearShare, YearWall};
pub use years::{YearWords, Years};

#[cfg(test)]
mod tests;
