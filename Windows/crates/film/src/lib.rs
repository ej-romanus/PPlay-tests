//! Reads films from the net, from files and from torrents. See `docs/engine.md`.

mod describe;
mod disk;
mod film;
mod link;
mod live;
mod matroska;
mod parts;
mod places;
pub mod policy;
mod seek;
mod setup;
mod store;
mod times;

use std::sync::Arc;

pub use film::Film;
pub use link::Link;
use pplay_reel::{Packet, Seconds, ff};

/// Makes what the first film needs of the net, so that it starts a few milliseconds sooner. Any thread may call it while the app has nothing to do.
pub fn get_ready() { let _ = link::ready(); }

/// Where a film is, and from where on it is wanted.
#[derive(Clone, Debug, Default)]
pub struct Source { /// http(s), a path, or the torrent server's address.
    pub url: String, pub headers: Vec<(String, String)>, /// The viewer takes it also from a server that can't prove who it is.
    pub trusts: bool, pub name: String, /// It looks there first.
    pub near: Seconds }

/// A font that a film brings along.
#[derive(Clone, Debug, PartialEq)]
pub struct Font { pub name: String, pub data: Arc<[u8]> }

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter { pub at: Seconds, pub title: String }

/// What is in a film.
#[derive(Clone, Debug, Default)]
pub struct About {
    /// What its pictures are like, before any of them is decoded.
    pub film: policy::Film,
    /// 0 if nobody knows, as for what comes live.
    pub length: Seconds,
    /// It comes as it happens. What came lately is kept, see [`Film::kept`], and it can be jumped to.
    pub is_live: bool,
    pub can_jump: bool,
    pub streams: Vec<ff::Stream>,
    /// Which of them the film is. `None` if there is only sound.
    pub picture: Option<usize>,
    pub chapters: Vec<Chapter>,
    /// Those that are large come later, as [`Step::Fonts`].
    pub fonts: Vec<Font>,
    /// How much of it a second takes, in millions of bits. 0 if nobody knows.
    pub megabits: f64,
    /// Pictures in a second. 0 if nobody knows.
    pub fps: f64,
    /// FFmpeg's name for the kind of file, such as "matroska,webm".
    pub container: String,
    /// In bytes. 0 if nobody knows.
    pub size: u64,
}

/// What comes next in a film.
pub enum Step {
    Packet(Packet),
    /// Nothing more comes until the next jump.
    End,
    /// Somebody wants to be elsewhere by now, or nothing can be had at this moment. Whoever asks again gets the next thing.
    Waits,
    /// More fonts of the film, which were too large to wait for.
    Fonts(Vec<Font>),
}

#[cfg(test)]
mod tests;
