//! What the engine says about a torrent, which of its files play, and the words for it.

use std::sync::Arc;

use pplay_base::net::NetError;
use pplay_base::{AppLanguage, dates, order, tr, tr_known};
use pplay_logic::core::Url;
use serde::Deserialize;

use crate::{Magnet, TorrentFile};

#[derive(Clone, Debug, PartialEq)]
pub enum TorrentProblem {
    Nobody,
    NoVideo,
    Failed(String),
    /// The engine gave no answer. It may have been stopped meanwhile, so it says nothing about the torrent.
    Silent(NetError),
}

impl TorrentProblem {
    /// The engine writes some for viewers, and gives on what the system said to it for the rest.
    fn is_sentence(reason: &str) -> bool { if AppLanguage::is_english() { reason.ends_with('.') } else { AppLanguage::find(reason).is_some() } }
}

impl std::fmt::Display for TorrentProblem {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        to.write_str(&match self {
            TorrentProblem::Nobody => tr!("Nobody who shares this can be reached right now. Try again later."),
            TorrentProblem::NoVideo => tr!("This link leads to files, but none of them is a video."),
            TorrentProblem::Failed(reason) if Self::is_sentence(reason) => tr_known(reason),
            TorrentProblem::Failed(_) => tr!("It couldn’t be opened. Try again, or pick another source."),
            TorrentProblem::Silent(problem) => problem.words(),
        })
    }
}

impl std::error::Error for TorrentProblem {}

/// A file as the engine lists it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SharedFile { pub name: String, pub path: String, pub length: i64 }

/// What the engine says about a torrent.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentStats {
    /// People it is connected to, and people it has heard of.
    pub peers: i64,
    pub unique: i64,
    /// Bytes per second.
    pub download_speed: f64,
    /// How much of the film is on this PC, from 0 to 1.
    #[serde(default)]
    pub stream_progress: Option<f64>,
    pub files: Arc<[SharedFile]>,
    /// The largest video, or the largest file if there is no video.
    #[serde(default)]
    pub guessed_file_idx: Option<i64>,
    /// Why the download stopped, such as on a full disk.
    #[serde(default)]
    pub error: Option<String>,
}

impl TorrentStats {
    pub fn words(&self) -> String { if self.peers == 0 { Self::looking() } else { tr!("%lld people, %@", count = self.peers, self.speed()) } }

    /// Said wherever such a source is about to play.
    pub fn warning() -> String { tr!("This comes from other people’s devices, and yours can send parts of it on. They can see your internet address meanwhile.") }
    pub fn looking() -> String { tr!("Looking for people who share this") }

    /// For the player's list of what it is doing: names and values.
    pub fn rows(&self) -> [(String, String); 3] {
        [(tr!("People"), tr!("%@ connected, %@ found", self.peers, self.unique)),
         (tr!("Download speed"), self.speed()),
         (tr!("On this device"), dates::percent(self.stream_progress.unwrap_or(0.0)))]
    }

    fn speed(&self) -> String { format!("{}/s", dates::bytes_in_digits(self.download_speed as i64)) }
}

/// A torrent whose files are known.
#[derive(Clone, Debug, PartialEq)]
pub struct Torrent {
    /// In the order they are watched. Samples and other short extras are left out.
    pub videos: Vec<TorrentFile>,
    /// `None` leaves it to the viewer.
    pub chosen: Option<TorrentFile>,
    /// Where the engine serves its files.
    pub folder: Url,
}

impl Torrent {
    pub fn new(stats: &TorrentStats, wanted: Option<i64>, folder: Url) -> Result<Torrent, TorrentProblem> {
        let mut videos: Vec<TorrentFile> = stats.files.iter().zip(0..)
            .map(|(file, index)| TorrentFile { index, name: file.name.clone(), path: file.path.clone(), length: file.length })
            .filter(TorrentFile::is_video)
            .collect();
        let main = videos.iter().find(|file| Some(file.index) == stats.guessed_file_idx).cloned().ok_or(TorrentProblem::NoVideo)?;
        videos.retain(|file| Some(file.index) == wanted || file.length >= main.length / 10);
        videos.sort_by(|one, other| order::standard_compare(&one.path, &other.path));
        let chosen = videos.iter().find(|file| Some(file.index) == wanted).cloned().or_else(|| (videos.len() == 1).then_some(main));
        Ok(Torrent { videos, chosen, folder })
    }

    pub fn link(&self, to: &TorrentFile) -> Url { inside(&self.folder, &to.index.to_string()) }

    /// Notes in the link which video plays, and gives its address. `None` if the viewer has to choose first, also when the link names a file that
    /// is no video.
    pub fn play(&self, magnet: &mut Magnet) -> Option<(&TorrentFile, Url)> {
        magnet.file = self.chosen.as_ref().map(|file| file.index);
        self.chosen.as_ref().map(|file| (file, self.link(file)))
    }
}

/// Another step of an address, which has no slash at its end.
pub(crate) fn inside(folder: &Url, name: &str) -> Url {
    let mut url = folder.clone();
    url.set_path(&format!("{}/{name}", folder.path().trim_end_matches('/')));
    url
}
