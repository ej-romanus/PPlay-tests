//! How everything moves. Ported from `App/Motion`.

mod card_place;
mod catches_up;
mod counted_number;
mod flight;
mod glances;
mod intro;
mod motions;
mod openings;
mod rolls;
mod showcase;
mod top;

pub use card_place::*;
pub use catches_up::*;
pub use counted_number::*;
pub use flight::*;
pub use glances::*;
pub use intro::*;
pub use motions::*;
pub use openings::*;
pub use rolls::*;
pub use showcase::*;
pub use top::*;

#[cfg(test)]
mod tests;
