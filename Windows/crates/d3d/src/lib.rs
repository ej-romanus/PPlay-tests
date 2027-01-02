//! Draws a [`pplay_draw::Scene`] with Direct3D 11, over the film in a plane of its own. Only Windows has it; elsewhere nothing
//! can be used, but what needs no graphics card is still built and tested.

// Elsewhere nobody uses all of it.
#![cfg_attr(not(windows), allow(dead_code))]

mod atlas;
mod bend;
mod masks;
mod plan;
mod shelves;
#[cfg(test)]
mod tests;

#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod graphics;
#[cfg(windows)]
pub mod stage;
#[cfg(windows)]
mod textures;

#[cfg(windows)]
pub use draw::{D3d, Drawn, Film, Offscreen, read_back};
#[cfg(windows)]
pub use graphics::{Graphics, Lock};
#[cfg(windows)]
pub use plan::Snap;
#[cfg(windows)]
pub use stage::{Plane, Shown, Stage, has_planes};
#[cfg(windows)]
pub use textures::Textures;
