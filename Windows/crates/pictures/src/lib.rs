//! Posters, artwork, stills and lettering: where they are, how they are fetched and cut, and what is kept of them. And the app's icons.
//!
//! [`Pictures`] is the store. A view asks it with an address and a [`Cut`]: [`Pictures::ready`] answers at once with what is in memory, and
//! [`Pictures::picture`] makes the rest away from the window's thread. [`TitlePictures`] and [`EpisodeStills`] say at which address to look.

mod artwork;
mod colours;
mod crew;
mod cut;
mod drawing;
mod episode_stills;
mod fit;
mod icons;
mod melt;
mod memory;
mod once_for_all;
mod picture_search;
mod pictures;
mod poster_rows;
mod source;
mod tint;
mod title_lettering;
mod title_pictures;
mod tvmaze;

pub use artwork::{ArtShape, ShownPicture};
pub use crew::Haste;
pub use cut::{Cut, notched};
pub use drawing::Drawing;
pub use episode_stills::{EpisodeStills, StillWay};
pub use icons::{Icon, icon, stretched};
pub use melt::Melt;
pub use once_for_all::{OnceForAll, Waiting};
pub use picture_search::{PictureFinder, PictureSearch};
pub use pictures::{Fetch, Pictures, live};
pub use poster_rows::PosterRows;
pub use tint::Tint;
pub use title_lettering::{Look as LetteringLook, TitleLettering};
pub use title_pictures::{PictureKind, TitlePictures, TitleWay, WantedPicture};
pub use tvmaze::{Found, Listed, Show, TVmaze};

/// TVmaze's list, for both who ask it.
fn shared_list() -> std::rc::Rc<TVmaze> {
    thread_local! { static LIST: std::rc::Rc<TVmaze> = std::rc::Rc::new(TVmaze::usual()); }
    LIST.with(Clone::clone)
}

#[cfg(test)]
mod tests;
