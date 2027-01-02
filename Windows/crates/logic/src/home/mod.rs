//! What Home shows, and how the viewer wants it.

mod charts;
mod deck;
mod deck_page;
mod endless_rows;
mod home_cards;
mod home_day;
mod home_head;
mod home_hero;
mod home_idea;
mod home_order;
mod home_page;
mod home_row;
mod home_shelf;
mod home_shown;
mod home_titles;
mod home_turns;
mod home_words;
mod kept_card;
mod newness;
mod open_title;
mod opinions;
mod ranked_poster;
mod row_maker;
mod seen_rows;
mod unwanted;

pub use charts::{Chart, ChartEntry, ChartSpan, Charts};
pub use deck::{Deck, DeckEnd, DeckGone, DeckPlace, DeckSide, DeckSwipe};
pub use deck_page::{DeckPage, Flying};
pub use endless_rows::{EndlessRows, Viewer};
pub use home_cards::{GesturesCard, GesturesTurn, HomeCard, HomeLack, StartCard};
pub use home_day::HomeDay;
pub use home_head::{HeadChoice, HeadWay, HomeHead};
pub use home_hero::{HeroScores, HomeHero};
pub use home_idea::{Dice, HomeIdea, HomePlan, Order, PlanFor, Theme, Way};
pub use home_order::HomeOrder;
pub use home_page::{HomePage, Slot};
pub use home_row::HomeRow;
pub use home_shelf::{HomePart, HomeShelf, ShelfState};
pub use home_shown::{HomeNow, HomeShown, Row};
pub use home_titles::{HomeFeatured, HomeKept, HomeKind};
pub use home_turns::HomeTurn;
pub use home_words::HomeWords;
pub use newness::Newness;
pub use open_title::OpenTitle;
pub use opinions::{Liked, Opinions, Thumb};
pub use ranked_poster::{Numeral, RankedPoster};
pub use row_maker::{MadeRow, RowAnswer, RowMaker, RowsFor};
pub use seen_rows::SeenRows;
pub use unwanted::Unwanted;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod charts_tests;
#[cfg(test)]
mod deck_tests;
#[cfg(test)]
mod endless_tests;
#[cfg(test)]
mod page_tests;
