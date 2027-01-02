//! What fingers, a mouse, a trackpad and a keyboard do with the film.

mod film_key;
mod film_touches;
mod fingers;
mod held_picture;
mod levels;
mod scroll_keys;
mod swipe;
mod touch_notes;

pub use film_key::{FilmKey, KeyCap};
pub use film_touches::{Act, FilmTouches, Gesture, Pointer};
pub use fingers::{Fingers, Loop, Shown, TouchedFilm};
pub use held_picture::{HeldPicture, Moved, NoPicture, held_place, held_way};
pub use levels::{Levels, ScreenLight, Volume};
pub use scroll_keys::ScrollKeys;
pub use swipe::{EndStop, Pinch, Swipe};
pub use touch_notes::{TouchNotes, Trouble};

#[cfg(test)]
mod tests;
