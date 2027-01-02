//! What the downloads need of the engine for films that people share, which is in a crate of its own. The app fills this.

use super::DownloadError;
use crate::core::Url;
use crate::platform::Later;
use crate::torrents::Magnet;
use std::path::PathBuf;
use std::rc::Rc;

/// The video to keep of a torrent: the one that was chosen, or else the largest.
#[derive(Clone, Debug, PartialEq)]
pub struct TorrentFilm { pub name: String, pub length: i64, /// Where the engine serves it.
    pub link: Url }

pub trait TorrentLoads {
    /// Finds the torrent's film, and keeps the engine running until this run closes. Each run has a number of its own.
    fn open(&self, magnet: &Magnet, run: u64) -> Later<Result<TorrentFilm, DownloadError>>;
    /// Counts from this call on.
    fn close(&self, run: u64);
    /// False if the engine isn't running, or doesn't answer any more.
    fn answers(&self) -> Later<bool>;
    /// Copies the film out of the engine into this file.
    fn copy(&self, to: PathBuf) -> Rc<dyn TorrentCopy>;
}

pub trait TorrentCopy {
    /// How much of the film is in the file.
    fn written(&self) -> i64;
    /// Goes on where an earlier copy stopped. Dropping it ends it.
    fn run(&self, film: &TorrentFilm) -> Later<Result<(), DownloadError>>;
}

/// For while there is no engine.
pub struct NoTorrents;

impl TorrentLoads for NoTorrents {
    fn open(&self, _: &Magnet, _: u64) -> Later<Result<TorrentFilm, DownloadError>> {
        Box::pin(async {
            Err(DownloadError::Torrent { words: pplay_base::tr!("Nobody who shares this can be reached right now. Try again later."), passes: true })
        })
    }
    fn close(&self, _: u64) {}
    fn answers(&self) -> Later<bool> { Box::pin(async { true }) }
    fn copy(&self, _: PathBuf) -> Rc<dyn TorrentCopy> { Rc::new(NoCopy) }
}

struct NoCopy;
impl TorrentCopy for NoCopy {
    fn written(&self) -> i64 { 0 }
    fn run(&self, _: &TorrentFilm) -> Later<Result<(), DownloadError>> { Box::pin(async { Err(super::DownloadProblem::CutShort.into()) }) }
}
