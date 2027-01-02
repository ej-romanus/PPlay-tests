//! Films that people share with each other. The engine for them comes with the player; this is what their links say.

mod magnet;
mod torrent;

pub use magnet::{Magnet, MagnetProblem};
pub use torrent::TorrentFile;
