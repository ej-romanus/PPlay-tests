//! Ported from `App/Home`.

mod deck_page;
mod home_blank;
mod home_page;
mod home_cards;
mod home_hero;
mod home_turns;
mod home_row;
mod kept_card;
mod ranked_poster;
mod wide_card;

pub use deck_page::*;
pub use home_blank::*;
pub use home_page::*;
pub use home_cards::*;
pub use home_hero::*;
pub use home_turns::*;
pub use home_row::*;
pub use kept_card::*;
pub use ranked_poster::*;
pub use wide_card::*;

/// The picture of something that Home shows, for the page to sign in.
pub fn shelf_artwork() -> Option<Url> { None }

use crate::prelude::Url;
