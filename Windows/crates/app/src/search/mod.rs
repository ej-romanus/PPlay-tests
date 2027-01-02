//! Ported from `App/Search`.

mod asked_rows;
mod described_rows;
mod discover_page;
mod genre_grid;
mod search_field;
mod search_ideas;
mod search_page;
mod search_results;
mod search_rows;

pub use asked_rows::*;
pub use described_rows::*;
pub use discover_page::*;
pub use genre_grid::*;
pub use search_field::*;
pub use search_ideas::*;
pub use search_page::*;
pub use search_results::*;
pub use search_rows::*;

use crate::prelude::*;

/// Chips beside each other, which move sideways where there are more than fit.
#[track_caller]
pub fn chip_row(chips: Vec<El>) -> El {
    part(move |cx| {
        let margin = cx.measures().margin();
        with_arrows(scroll(Axis::Across, hstack(6.0, chips.clone())).margins(Insets::new(0.0, margin, 0.0, margin)).no_bar().spills(), 32.0)
    })
}
