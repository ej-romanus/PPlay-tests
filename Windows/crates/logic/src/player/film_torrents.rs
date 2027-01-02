//! What the player needs of whoever fetches torrents.

use super::InfoRow;
use crate::core::Url;
use crate::platform::Later;
use crate::torrents::{Magnet, TorrentFile};

/// A torrent whose files are known.
#[derive(Clone, Debug)]
pub struct FoundTorrent {
    /// In the order they are watched.
    pub videos: Vec<TorrentFile>,
    /// `None` leaves it to the viewer.
    pub chosen: Option<TorrentFile>,
    /// Where the files are served.
    pub folder: Url,
}

impl FoundTorrent {
    pub fn link(&self, to: &TorrentFile) -> Url {
        let mut link = self.folder.clone();
        if let Ok(mut parts) = link.path_segments_mut() { parts.pop_if_empty().push(&to.index.to_string()); }
        link
    }
}

/// How a torrent is going.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TorrentActivity {
    /// "12 people, 3 MB/s".
    pub words: String,
    pub rows: Vec<InfoRow>,
    /// Why the download stopped, such as on a full device.
    pub error: Option<String>,
}

/// Where a player gets its torrents. `player` is the same number for as long as there is that player.
pub trait FilmTorrents {
    /// Finds the torrent's files, and keeps the engine running until this player closes. What went wrong is in words for the viewer.
    fn open(&self, magnet: &Magnet, player: u64) -> Later<Result<FoundTorrent, String>>;
    fn close(&self, player: u64) -> Later<()>;
    /// False if the engine isn't running any more.
    fn answers(&self) -> Later<bool>;
    fn activity(&self, magnet: &Magnet) -> Later<Option<TorrentActivity>>;
}

/// For as long as there is nobody who fetches them.
pub struct NoTorrents;

impl FilmTorrents for NoTorrents {
    fn open(&self, _: &Magnet, _: u64) -> Later<Result<FoundTorrent, String>> { Box::pin(async { Err(super::PlaybackFailure::not_opened()) }) }
    fn close(&self, _: u64) -> Later<()> { Box::pin(async {}) }
    fn answers(&self) -> Later<bool> { Box::pin(async { true }) }
    fn activity(&self, _: &Magnet) -> Later<Option<TorrentActivity>> { Box::pin(async { None }) }
}
