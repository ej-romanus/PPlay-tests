//! Films that people share with each other: App/Torrents, and the engine for it from Libraries/Torrents.
//!
//! * [`TorrentEngine`] runs the engine while a player needs it. The engine is a library of its own, `pptorrent.dll`, which is loaded with the first
//!   such film and never let go again. It serves films at an address that only this PC can reach.
//! * [`TorrentSource`] is where a player gets its torrents, so that a test can stand in for the engine. [`Machine`] is the same one step below: the
//!   four functions of the library.
//! * [`TorrentServer`] is what can be asked of the engine, [`TorrentConfig`] what it is started with.
//! * [`Torrent`], [`TorrentStats`] and [`TorrentProblem`] are what it says, with the words for it. `Magnet` and `TorrentFile` are in `pplay-logic`.
//! * [`TorrentSeat`] is what a player does with its torrent: finds it, stops it while the film is paused out of sight, and has it back.
//! * [`FileCopy`] copies a film out of the engine into a file, for downloads.
//!
//! Everything belongs to the window's thread and never holds it up: the library is only called on a thread of its own.

mod config;
mod engine;
mod file_copy;
mod library;
mod seat;
mod server;
mod torrent;

pub use config::TorrentConfig;
pub use engine::{Later, Player, TorrentEngine, TorrentSource};
pub use file_copy::{CopyProblem, FileCopy};
pub use library::{Library, Machine};
pub use pplay_logic::torrents::{Magnet, MagnetProblem, TorrentFile};
pub use seat::{Stage, TorrentSeat};
pub use server::TorrentServer;
pub use torrent::{SharedFile, Torrent, TorrentProblem, TorrentStats};

#[cfg(test)]
mod tests;
