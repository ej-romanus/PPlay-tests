//! Draws one picture of a film for the screen, on the graphics card. See `docs/engine.md`.
//!
//! What is only numbers is here for every system, with a twin in plain Rust of what the shaders do with it. What speaks to the card is only there on Windows.
// Elsewhere nobody uses all of it.
#![cfg_attr(not(windows), allow(dead_code))]

mod aside;
mod bars;
#[cfg(windows)]
mod card;
#[cfg(windows)]
mod chain;
mod curves;
#[cfg(windows)]
mod drawn;
mod ease;
pub mod files;
#[cfg(windows)]
mod film;
mod fine;
#[cfg(windows)]
mod finer;
mod kept;
mod light;
mod look;
mod nets;
#[cfg(windows)]
mod painter;
mod place;
#[cfg(windows)]
mod quiet;
mod sizing;
mod tone;
#[cfg(test)]
mod twin;
#[cfg(windows)]
mod whole;
mod work;
#[cfg(test)]
mod tests;
#[cfg(all(test, windows))]
mod card_tests;
#[cfg(all(test, windows))]
mod drawn_tests;

pub use bars::Bars;
pub use look::{Colours, Detail, Effect, Lift, Look, Recipe, Room, Screen, Steps};
#[cfg(windows)]
pub use painter::{Drawn, Painter, State, Target};
pub use place::{Part, Placing};

/// Whether a shader file by that name is one of the networks that are built in, which [`Effect::Net`] takes.
pub fn is_net(file: &str) -> bool { nets::knows(kept::named(file).0) }
/// Milliseconds that a card needs for a million dots of a film with a network, 0 where nobody can say. The first time on a card it is measured, which takes
/// seconds: never on a thread that anybody waits for.
#[cfg(windows)]
pub fn time_of(graphics: &pplay_d3d::Graphics, net: &str) -> f64 { nets::Net::expected(graphics, net, (1000, 1000)) }
