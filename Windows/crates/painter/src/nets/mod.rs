//! The networks that make a film larger, on the graphics card. This is their face to the painter, which knows nothing of what is inside.
//!
//! All of it is called on the thread that draws, with [`Graphics::lock`] held for `run`. `open` is called on a thread of its own, without that lock.
//!
//! What they are made of is in `model.rs`, how a card does that in `plan.rs`, and `shaders/nets/` has the shaders and the weights.

mod code;
pub(crate) mod halves;
mod model;
mod pace;
mod plan;
#[cfg(test)]
mod twin;

#[cfg(windows)]
mod card;
#[cfg(windows)]
mod choose;
#[cfg(windows)]
mod line;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod tensor;
#[cfg(all(test, windows))]
mod tests;
#[cfg(test)]
mod write;

#[cfg(windows)]
pub use choose::{Seen, Trial, Way};
#[cfg(windows)]
pub use tensor::own_ways;
#[cfg(windows)]
pub use line::Line;
#[cfg(windows)]
pub use net::{Input, Net, Output};
#[cfg(windows)]
use net::{broken, made};
pub use pace::ladder;

/// What a network is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meant { Films, Drawings }

/// One that there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    /// As the shader file is called that it came from, without `.glsl`.
    pub name: &'static str,
    pub meant: Meant,
    /// How many dots it makes of one, each way.
    pub scale: u32,
    /// It makes the film's colour as well, or nothing else.
    pub has_colour: bool,
    /// It sees the whole picture with its three colours instead of light alone, and gives one. The one for colour sees light, blue and red.
    pub sees_picture: bool,
}

pub fn knows(name: &str) -> bool { model::Model::knows(name) }

/// All of them.
pub fn all() -> Vec<About> {
    model::Model::names().filter_map(|name| {
        let model = model::Model::read(name)?;
        let is_for_films = ["PPlay_Film", "ArtCNN_C4F16_Film", "FSRCNNX", "nnedi3"].iter().any(|start| name.starts_with(start));
        Some(About { name, meant: if is_for_films { Meant::Films } else { Meant::Drawings }, scale: model.scale(), has_colour: model.has_colour(),
            sees_picture: model.sees_picture() })
    }).collect()
}
