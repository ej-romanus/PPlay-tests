//! Films and episodes that are kept on this device.

mod away_work;
mod download;
mod download_folder;
mod download_getter;
mod download_signs;
mod download_subtitles;
mod download_words;
#[allow(clippy::module_inception)]
mod downloads;
mod downloads_page;
mod ending;
mod fresh_source;
mod link_fetcher;
mod next_episodes;
mod torrent_loads;

pub use away_work::{AwayProgress, AwayWork};
pub use download::{Download, DownloadError, DownloadId, DownloadOrigin, DownloadProblem, DownloadState, DownloadStep, KeptSubtitles, OfferedSubtitles};
pub use download_folder::DownloadFolder;
pub use download_getter::{DownloadGetter, GetterProblem, WantedDownload};
pub use download_signs::{DownloadPace, DownloadSign, downloads_item};
pub use download_subtitles::{DownloadSubtitles, FoundSubtitleFiles, SubtitleAnswer, Unkept, words_at};
pub use download_words::{DownloadGroup, DownloadList, DownloadRoom, DownloadSeen, DownloadWords, EpisodeName};
pub use downloads::{Downloads, DownloadsWith, Hold};
pub use downloads_page::{DownloadsPage, GroupWords, HowWords, LoadingEnd, ReadyRow, RemoveWatched, WayButton};
pub use ending::Ending;
pub use fresh_source::{FoundSource, FreshSource};
pub use link_fetcher::{LinkEvent, LinkFetcher};
use link_fetcher::LinkResume;
pub use torrent_loads::{NoTorrents, TorrentCopy, TorrentFilm, TorrentLoads};

#[cfg(test)]
mod tests;
