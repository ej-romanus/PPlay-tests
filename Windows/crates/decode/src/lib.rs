//! Makes pictures and sound out of what a film holds. See `docs/engine.md`.

/// Atmos in TrueHD, which the Swift app uses as well. It is made to be a library of its own for that, so it is a part of this one here.
#[path = "../../../../Libraries/Atmos/src/lib.rs"]
#[allow(dead_code, clippy::all)]
mod atmos;
pub mod card;
mod dolby;
mod height;
mod kept;
mod one;
pub mod pictures;
mod pixels;
pub mod sdr;
mod second;
pub mod sounds;
pub mod strip;

#[cfg(test)]
mod picture_tests;
#[cfg(test)]
mod sound_tests;
#[cfg(test)]
mod clips;

pub use card::Card;
pub use pictures::{PictureWish, Pictures, Way, before};
pub use sounds::{SoundWish, Sounds};
pub use strip::{Small, Strip, Tape};
