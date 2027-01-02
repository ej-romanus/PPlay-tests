//! The engine as the app's player: what the viewer chose goes in, and what the pages show comes out. See `docs/engine.md`.
//!
//! - [`FilmPlayer`]: the `PlayerBackend` of the app, on any kind of screen.
//! - `tracks`, `words` and `effects`: a film's tracks, its subtitles and its look, from the app's words to the engine's.
//! - [`FilmSeat`]: says which film the window shows. `windows::Hall` is such a window.
//! - [`Paints`]: what a screen has to do for that besides showing pictures.

mod easel;
mod effects;
mod film_player;
pub mod memory;
mod picture_file;
mod seat;
#[cfg(test)]
mod tests;
mod tracks;
#[cfg(windows)]
mod wic;
#[cfg(windows)]
pub mod windows;
mod words;

pub use easel::{Painted, Paints};
pub use film_player::{FilmPlayer, Hangs, Tells};
pub use picture_file::picture_formats;
pub use seat::FilmSeat;
