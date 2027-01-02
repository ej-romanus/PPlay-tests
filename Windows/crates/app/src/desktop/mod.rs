//! What only the app on a computer has: its window, its keys, and when it starts and ends. Ported from `App/Mac`.

mod caption_buttons;
#[cfg(debug_assertions)]
mod demo_pictures;
mod films;
mod main_window;
mod place_commands;
mod pplay_windows;
#[cfg(debug_assertions)]
mod rehearsal;
#[cfg(debug_assertions)]
mod steps;

pub use caption_buttons::*;

pub use main_window::*;
pub use place_commands::*;
pub use pplay_windows::*;

/// Says it to someone who can't see the window.
pub fn announce(words: &str) { pplay_ui::reader::announce(words) }
