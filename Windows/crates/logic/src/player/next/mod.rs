//! What comes after a film or an episode.

mod add_films_panel;
mod after_page;
mod ending;
mod episodes_panel;
mod up_next;
mod up_next_card;

pub use add_films_panel::AddFilmsPanel;
pub use after_page::AfterFilm;
pub use ending::Ending;
pub use episodes_panel::EpisodesPanel;
pub use up_next::{Closing, Moment, NextCard, NextWishes, UpNext};
pub use up_next_card::{CardKind, NextButton, NextShown, UpNextCard};

#[cfg(test)]
mod tests;
