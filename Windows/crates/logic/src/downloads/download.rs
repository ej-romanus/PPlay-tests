//! One film or episode that is kept on this device, or on its way there.

use crate::core::{Refused, Url};
use crate::player::tracks::Spoken;
use crate::player::{PlaybackSettings, StandInClip};
use crate::shell::{FilmAbout, TitleRef};
use crate::torrents::{Magnet, TorrentFile};
use pplay_base::net::NetError;
use pplay_base::{AppLanguage, Date, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::BuildHasher;
use std::io;

/// Tells one download from every other, and begins the names of its files. It is written as Swift's `UUID` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct DownloadId(u128);

impl DownloadId {
    #[allow(clippy::new_without_default)]
    pub fn new() -> DownloadId {
        // Each of these begins at another place that nobody can guess.
        let half = || u128::from(std::hash::RandomState::new().hash_one(0));
        DownloadId((half() << 64 | half()) & !(0xf << 76 | 0x3 << 62) | 0x4 << 76 | 0x2 << 62)
    }

    pub fn read(text: &str) -> Option<DownloadId> {
        let is_right = text.len() == 36 && text.bytes().enumerate().all(|(place, byte)| match place { 8 | 13 | 18 | 23 => byte == b'-', _ => byte.is_ascii_hexdigit() });
        if is_right { u128::from_str_radix(&text.replace('-', ""), 16).ok().map(DownloadId) } else { None }
    }
}

impl std::fmt::Display for DownloadId {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        let id = self.0;
        write!(to, "{:08X}-{:04X}-{:04X}-{:04X}-{:012X}", id >> 96, id >> 80 & 0xffff, id >> 64 & 0xffff, id >> 48 & 0xffff, id & 0xffff_ffff_ffff)
    }
}

impl From<DownloadId> for String { fn from(id: DownloadId) -> String { id.to_string() } }
impl TryFrom<String> for DownloadId {
    type Error = &'static str;
    fn try_from(text: String) -> Result<DownloadId, &'static str> { DownloadId::read(&text).ok_or("that is no id") }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(from = "KeptState", into = "KeptState")]
pub enum DownloadState {
    /// Its turn hasn't come, or it waits for Wi-Fi.
    #[default]
    Waiting,
    Running,
    Paused,
    /// Why, in words for the viewer. It can be tried again.
    Failed(String),
    Done,
}

/// As Swift writes it: `{"waiting":{}}` and `{"failed":{"_0":"…"}}`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum KeptState { Waiting {}, Running {}, Paused {}, Failed { _0: String }, Done {} }

impl From<KeptState> for DownloadState {
    fn from(kept: KeptState) -> DownloadState {
        match kept {
            KeptState::Waiting {} => DownloadState::Waiting,
            KeptState::Running {} => DownloadState::Running,
            KeptState::Paused {} => DownloadState::Paused,
            KeptState::Failed { _0: why } => DownloadState::Failed(why),
            KeptState::Done {} => DownloadState::Done,
        }
    }
}

impl From<DownloadState> for KeptState {
    fn from(state: DownloadState) -> KeptState {
        match state {
            DownloadState::Waiting => KeptState::Waiting {},
            DownloadState::Running => KeptState::Running {},
            DownloadState::Paused => KeptState::Paused {},
            DownloadState::Failed(why) => KeptState::Failed { _0: why },
            DownloadState::Done => KeptState::Done {},
        }
    }
}

/// The same without the reason, for who only wants to know how it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadStep { Waiting, Running, Paused, Failed, Done }

impl DownloadState {
    pub fn is_failed(&self) -> bool { matches!(self, DownloadState::Failed(_)) }

    pub fn step(&self) -> DownloadStep {
        match self {
            DownloadState::Waiting => DownloadStep::Waiting,
            DownloadState::Running => DownloadStep::Running,
            DownloadState::Paused => DownloadStep::Paused,
            DownloadState::Failed(_) => DownloadStep::Failed,
            DownloadState::Done => DownloadStep::Done,
        }
    }
}

/// Where it comes from.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOrigin {
    pub source: String,
    /// For the core, which can play the source again from this after it is gone from the screen.
    pub saved: String,
    /// Not for a torrent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<Url>,
    pub headers: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magnet: Option<Magnet>,
    /// The file's name, as far as the add-on told it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Where add-ons still have to be asked for subtitles.
    pub asks_subtitles: Vec<Url>,
    pub offered: Vec<OfferedSubtitles>,
    /// The viewer chose this source by hand, so no other takes its place. `None` for downloads from before that was kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_picked: Option<bool>,
    /// The add-on's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addon: Option<String>,
    /// Where add-ons were asked for subtitles, also after they answered. The next episode's are found the same way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles_from: Option<Vec<Url>>,
    /// The episode before it was watched from the device, and the viewer wants the next ones there too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came_by_itself: Option<bool>,
    /// How large the add-on said it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub promised: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct OfferedSubtitles { pub url: Url, pub title: String, pub language: String }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct KeptSubtitles {
    /// In the downloads' folder, which moves when the app is updated.
    pub file: String,
    pub title: String,
    pub language: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: DownloadId,
    pub title: TitleRef,
    pub about: FilmAbout,
    pub state: DownloadState,
    pub bytes: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
    /// Bytes per second, while it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// Until all of it is here, as long as `speed` is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes_left: Option<i64>,

    pub origin: DownloadOrigin,
    /// In the downloads' folder, once it is done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub subtitles: Vec<KeptSubtitles>,
    /// Where the viewer stopped, for a title that the account can't remember.
    pub place: f64,
    /// While it waits: a new link is being asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_renewing: Option<bool>,
    /// Why it failed can pass by itself. PPlay tries again after this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again: Option<Date>,
    /// It stopped because the device is too full, and goes on once there is room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lacks_room: Option<bool>,
    /// It was played from here to its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_seen: Option<bool>,
    /// Where it was made and what kind of film it is, which tell the language that it starts in. Without a connection nobody else says that.
    /// `None` for downloads from before that was kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub countries: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genres: Option<Vec<String>>,
}

impl Download {
    pub fn new(title: TitleRef, about: FilmAbout, origin: DownloadOrigin) -> Download {
        Download {
            id: DownloadId::new(), title, about, state: DownloadState::Waiting, bytes: 0, size: None, speed: None, minutes_left: None, origin, file: None,
            subtitles: Vec::new(), place: 0.0, is_renewing: None, again: None, lacks_room: None, is_seen: None, countries: None, genres: None,
        }
    }

    pub fn is_playable(&self) -> bool { self.state == DownloadState::Done }

    /// From 0 to 1. `None` while the size isn't known.
    pub fn share(&self) -> Option<f64> {
        match self.size {
            Some(size) if size > 0 => Some((self.bytes as f64 / size as f64).min(1.0)),
            _ => self.is_playable().then_some(1.0),
        }
    }

    /// What it will still take, as far as anyone knows.
    pub fn missing(&self) -> i64 { (self.size.unwrap_or(0) - self.bytes).max(0) }

    pub fn is_moving(&self) -> bool { matches!(self.state, DownloadState::Running | DownloadState::Waiting) }

    /// What it takes to list and play it once it is complete. Even a poster's address can have the viewer's key for its service in it.
    pub fn without_links(&self) -> Download {
        let mut plain = self.clone();
        plain.origin = DownloadOrigin::default();
        (plain.title.poster, plain.title.background) = (None, None);
        (plain.about.art, plain.about.poster, plain.about.logo) = (None, None, None);
        plain
    }

    /// For what another version of PPlay left out of the list. Something new here needs a value in it, also inside what is optional.
    pub fn example() -> Download {
        let nowhere = Url::parse("file:///").expect("that is an address");
        let origin = DownloadOrigin {
            magnet: Some(Magnet::example()), offered: vec![OfferedSubtitles { url: nowhere, title: String::new(), language: String::new() }], promised: Some(0),
            ..DownloadOrigin::default()
        };
        Download {
            state: DownloadState::Paused, minutes_left: Some(0), subtitles: vec![KeptSubtitles { file: String::new(), title: String::new(), language: String::new() }],
            lacks_room: Some(false), is_seen: Some(false), countries: Some(vec![]), genres: Some(vec![]),
            ..Download::new(TitleRef::new("movie", "", ""), FilmAbout::default(), origin)
        }
    }

    pub const NEEDED: [&'static str; 4] = ["id", "origin.magnet.hash", "origin.offered.url", "subtitles.file"];

    /// The ending that belongs to the film. Players read what is inside, but not every one of them does so first.
    pub fn ending(names: &[Option<&str>], r#type: Option<&str>) -> &'static str {
        for name in names.iter().flatten() {
            let Some((_, ending)) = name.rsplit_once('.') else { continue };
            if let Some(known) = TorrentFile::VIDEOS.iter().find(|known| ending.eq_ignore_ascii_case(known)) { return known }
        }
        match r#type.map(str::to_lowercase).as_deref() { Some("video/mp4") => "mp4", Some("video/quicktime") => "mov", _ => "mkv" }
    }

    /// All that came with the source, and from the add-ons only the viewer's languages, a few of each.
    pub fn wanted(own: &[OfferedSubtitles], more: Vec<OfferedSubtitles>) -> Vec<OfferedSubtitles> {
        let mut languages = vec![PlaybackSettings::subtitles()];
        languages.extend_from_slice(AppLanguage::preferred());
        Download::wanted_in(&languages, own, more)
    }

    pub fn wanted_in(languages: &[impl AsRef<str>], own: &[OfferedSubtitles], more: Vec<OfferedSubtitles>) -> Vec<OfferedSubtitles> {
        let mut mine: FxHashSet<String> = languages.iter().map(|language| Spoken::code(language.as_ref())).collect();
        mine.insert("en".into());
        let (mut counts, mut seen) = (FxHashMap::<String, usize>::default(), own.iter().map(|one| one.url.clone()).collect::<FxHashSet<_>>());
        let mut wanted: Vec<OfferedSubtitles> = own.iter().take(10).cloned().collect();
        wanted.extend(more.into_iter().filter(|one| {
            let language = Spoken::code(&one.language);
            if !mine.contains(&language) || counts.get(&language).is_some_and(|count| *count >= 3) || !seen.insert(one.url.clone()) { return false }
            *counts.entry(language).or_default() += 1;
            true
        }));
        wanted
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadProblem { NotAFile, NoAddress, NoRoom, Refused(u16), CutShort, NotReady }

impl std::fmt::Display for DownloadProblem {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        to.write_str(&match self {
            DownloadProblem::NotAFile => tr!("This source can’t be downloaded, because it isn’t one file. Pick another one."),
            DownloadProblem::NoAddress => tr!("This source has no address that PPlay can download from."),
            DownloadProblem::NoRoom => tr!("There isn’t enough room for this. Make some space, or leave less free in Downloads."),
            DownloadProblem::Refused(404 | 410 | 403 | 401) => tr!("This link no longer works. Pick the source again."),
            DownloadProblem::Refused(status) => tr!("The server refused the download. It answered %@.", status),
            DownloadProblem::CutShort => tr!("The connection was lost before all of it was here."),
            DownloadProblem::NotReady => StandInClip::reason(),
        })
    }
}

impl DownloadProblem {
    /// Whether the source itself is no good any more. A new link can help, and time can't.
    pub fn is_about_the_link(self) -> bool {
        match self {
            DownloadProblem::NotAFile | DownloadProblem::NoAddress => true,
            DownloadProblem::Refused(status) => (400..500).contains(&status) && ![408, 425, 429].contains(&status),
            DownloadProblem::NoRoom | DownloadProblem::CutShort | DownloadProblem::NotReady => false,
        }
    }

    /// Playlists and web pages answer like any file would.
    pub fn of(status: u16, r#type: Option<&str>) -> Option<DownloadProblem> {
        if !(200..300).contains(&status) { return Some(DownloadProblem::Refused(status)) }
        let r#type = r#type.unwrap_or_default().to_lowercase();
        let is_none = r#type.starts_with("text/") || ["mpegurl", "dash+xml", "json"].iter().any(|one| r#type.contains(one));
        is_none.then_some(DownloadProblem::NotAFile)
    }
}

/// Why a download stopped or never began. Its words are for the viewer.
#[derive(Clone, Debug, PartialEq)]
pub enum DownloadError {
    Problem(DownloadProblem),
    Net(NetError),
    /// The core has no address for it.
    Refused(String),
    /// The engine for torrents said so.
    /// - `passes`: nobody who has it can be reached at the moment.
    Torrent { words: String, passes: bool },
    /// The disk, in Windows' words.
    Disk(String),
}

impl DownloadError {
    pub fn problem(&self) -> Option<DownloadProblem> { if let DownloadError::Problem(problem) = self { Some(*problem) } else { None } }
    pub fn is_about_the_link(&self) -> bool { self.problem().is_some_and(DownloadProblem::is_about_the_link) }

    /// No connection, or a server or other people who aren't there at the moment.
    pub fn passes(&self) -> bool {
        match self {
            DownloadError::Problem(DownloadProblem::CutShort | DownloadProblem::NotReady) => true,
            DownloadError::Problem(DownloadProblem::Refused(status)) => !DownloadProblem::Refused(*status).is_about_the_link(),
            DownloadError::Net(problem) => *problem != NetError::BadUrl,
            DownloadError::Torrent { passes, .. } => *passes,
            DownloadError::Problem(_) | DownloadError::Refused(_) | DownloadError::Disk(_) => false,
        }
    }
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DownloadError::Problem(problem) => problem.fmt(to),
            DownloadError::Net(problem) => to.write_str(&problem.words()),
            DownloadError::Refused(words) | DownloadError::Torrent { words, .. } | DownloadError::Disk(words) => to.write_str(words),
        }
    }
}

impl std::error::Error for DownloadError {}
impl From<DownloadProblem> for DownloadError { fn from(problem: DownloadProblem) -> DownloadError { DownloadError::Problem(problem) } }
impl From<NetError> for DownloadError { fn from(problem: NetError) -> DownloadError { DownloadError::Net(problem) } }
impl From<Refused> for DownloadError { fn from(problem: Refused) -> DownloadError { DownloadError::Refused(problem.0) } }

impl From<io::Error> for DownloadError {
    fn from(problem: io::Error) -> DownloadError {
        // The disk was full before it was measured again. It goes on by itself once there is room.
        if matches!(problem.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) { return DownloadProblem::NoRoom.into() }
        DownloadError::Disk(problem.to_string())
    }
}
