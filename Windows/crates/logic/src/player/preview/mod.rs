//! Small pictures of a film for the timeline and the list of chapters.

mod film_strip;
mod picture_taker;
mod previews;
mod scrub;

pub use film_strip::{FilmStrip, PreviewPicture};
pub use picture_taker::{FilmPictures, PictureTaker};
pub use previews::{Landing, PreviewTimes, Previews};
pub use scrub::Scrub;

#[cfg(test)]
mod tests;
