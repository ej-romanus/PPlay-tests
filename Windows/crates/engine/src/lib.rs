//! The player of films. See `docs/engine.md`.
//!
//! - [`Player`]: what the app has. Wishes go in, and [`Event`]s come out.
//! - `core`: what all threads know together, and the rules for when the film plays, waits and is over.
//! - `tray`: what was read and waits for its decoders.
//! - `threads`: who reads, and who decodes pictures and sound.
//! - [`beside`]: a second look into the same film, for the timeline's pictures.

pub mod beside;
mod core;
mod player;
mod threads;
mod tray;
#[cfg(test)]
mod tests;

pub use crate::core::{Event, Route, Shows, State};
pub use player::{Jump, Opening, Player};
pub use tray::Heard;
