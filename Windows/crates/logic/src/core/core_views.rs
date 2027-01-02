//! What the core shows, one struct for each view. They mirror Libraries/Core/src/view.rs: change both together.

use super::address::{Url, lenient};
use pplay_base::dates::Date;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Dates come from the core in seconds since 1970.
mod since_1970 {
    use super::Date;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Date, D::Error> { Ok(Date::from_1970(f64::deserialize(from)?)) }
    pub fn serialize<S: Serializer>(date: &Date, to: S) -> Result<S::Ok, S::Error> { to.serialize_f64(date.since_1970()) }

    pub mod maybe {
        use super::*;
        pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Date>, D::Error> { Ok(Option::<f64>::deserialize(from)?.map(Date::from_1970)) }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum LoadState {
    /// Not asked for yet.
    #[default]
    Waiting,
    Loading,
    Ready,
    Empty,
    Failed,
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AccountState {
    #[default]
    Guest,
    SigningIn,
    SignedIn,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub state: AccountState,
    pub email: Option<String>,
    /// The account's add-ons didn't load, so these are the ones on this device. They can't be changed until they have.
    #[serde(default)]
    pub addons_failed: bool,
    /// The account's library didn't load, so this is what the device remembers.
    #[serde(default)]
    pub library_failed: bool,
    /// What plays is kept on Trakt as well.
    #[serde(default)]
    pub has_trakt: bool,
    /// Where the viewer connects the two.
    #[serde(default, deserialize_with = "lenient::one")]
    pub trakt_page: Option<Url>,
    /// What they had here as a guest and the account doesn't have. They are asked whether it shall come along.
    pub luggage: Option<Luggage>,
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Luggage {
    pub addons: i64,
    pub titles: i64,
}

/// A code to approve on another device.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct SignInCode {
    pub state: LoadState,
    pub code: Option<String>,
    #[serde(default, deserialize_with = "lenient::one")]
    pub link: Option<Url>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum PosterShape {
    #[default]
    Poster,
    Landscape,
    Square,
}

impl From<PosterShape> for pplay_core::PosterShape {
    fn from(shape: PosterShape) -> Self {
        match shape {
            PosterShape::Poster => pplay_core::PosterShape::Poster,
            PosterShape::Landscape => pplay_core::PosterShape::Landscape,
            PosterShape::Square => pplay_core::PosterShape::Square,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Poster {
    pub id: String,
    pub r#type: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    pub shape: PosterShape,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    /// The day it came out, as "2026-03-08".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    /// Only what comes from the lists of popular titles has these two: wide artwork, and the title's own lettering.
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub background: Option<Url>,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub logo: Option<Url>,
    /// It won one. Only those lists tell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_oscar: Option<bool>,
}

/// A title the viewer has a history with.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeptTitle {
    pub id: String,
    pub r#type: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    pub shape: PosterShape,
    /// The film or episode they were last at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    /// `None` with an episode where every season is a title of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<i64>,
    /// How much of it they have seen, from 0 to 1.
    pub progress: f64,
    /// What is left of it, in seconds, once its length is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<f64>,
    pub watched: bool,
    /// Episodes that came out since.
    pub new_episodes: i64,
    /// A few seconds of a film or of a first episode, which may have been a mistake.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub barely_begun: Option<bool>,
    /// Something of it was seen, and something may be left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub begun: Option<bool>,
    /// How often it was watched to its end. For a series, how many episodes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<i64>,
    /// When it came into the library, in seconds since 1970.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<f64>,
}

/// More about a title than its row says, for what Home shows large. `Describe` asks for it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct About {
    pub id: String,
    pub r#type: String,
    pub state: LoadState,
    // Known once `state` is `Ready`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub background: Option<Url>,
    /// Its name in its own lettering.
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub logo: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    /// How many a series has, without the specials.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seasons: Option<i64>,
    pub in_library: bool,
    /// The film or episode that was asked for with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<AboutVideo>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct AboutVideo {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<i64>,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<Url>,
}

/// What the viewer has watched, in the library or not. It goes through all of it, so it is only made for the page that shows it.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WatchedPast {
    /// In all, as far as the account knows.
    pub seconds: f64,
    pub films: i64,
    pub series: i64,
    /// What took most of the time.
    pub most: Vec<PastEntry>,
    /// The last ones first.
    pub titles: Vec<PastEntry>,
    /// All that says something about what they like: also series of which only episodes are marked, and films they saw a good part of.
    #[serde(default)]
    pub taste: Vec<PastEntry>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PastEntry {
    pub title: KeptTitle,
    /// How long they have watched it, in seconds.
    pub seconds: f64,
    /// The last time.
    #[serde(default, with = "since_1970::maybe")]
    pub last: Option<Date>,
    /// How many of a series are marked as watched, by playing them or by hand.
    #[serde(default)]
    pub episodes: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct BoardRow {
    /// Stays the same from launch to launch, so an order of the viewer's own can go by it.
    pub id: String,
    pub name: String,
    pub r#type: String,
    pub addon: String,
    /// `Waiting` until `ShowRows` asks for it.
    pub state: LoadState,
    pub problem: Option<String>,
    /// Home and the pages show the same ones, and none of them copies any.
    pub items: Arc<Vec<Poster>>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub text: String,
    /// Of all rows together: `Loading` until one has something, `Empty` if none does.
    pub state: LoadState,
    pub problem: Option<String>,
    /// Without those that found nothing.
    pub rows: Vec<BoardRow>,
}

/// One catalogue at a time, with everything in it.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Discover {
    pub types: Vec<Choice>,
    pub catalogues: Vec<Choice>,
    pub filters: Vec<Filter>,
    pub state: LoadState,
    pub problem: Option<String>,
    pub items: Arc<Vec<Poster>>,
    /// `MoreOfDiscover` brings the next page. Not while one is loading.
    pub has_more: bool,
}

/// One of several lists in Discover or among the add-ons.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub id: String,
    /// Empty for "all of them". A type's is the core's word for it, such as "movie".
    pub name: String,
    pub addon: Option<String>,
    pub selected: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// The add-on's word for it, such as "genre". No two have the same.
    pub name: String,
    pub options: Vec<Choice>,
}

/// The episodes that come out in a month, of the series in the library.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CalendarMonth {
    pub year: i64,
    /// From 1 to 12.
    pub month: i64,
    pub state: LoadState,
    pub problem: Option<String>,
    /// By date, with a day more on both sides: which day it is depends on where the viewer is.
    pub episodes: Vec<Coming>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Coming {
    /// The episode's.
    pub id: String,
    /// The id of its series.
    pub title: String,
    pub r#type: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<i64>,
    #[serde(with = "since_1970")]
    pub released: Date,
}

/// The core's own orders of the library.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LibrarySort {
    #[serde(rename = "lastwatched")]
    LastWatched,
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "namereverse")]
    NameReversed,
    #[serde(rename = "timeswatched")]
    TimesWatched,
    #[serde(rename = "watched")]
    Watched,
    #[serde(rename = "notwatched")]
    NotWatched,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 6] =
        [LibrarySort::LastWatched, LibrarySort::Name, LibrarySort::NameReversed, LibrarySort::TimesWatched, LibrarySort::Watched, LibrarySort::NotWatched];
}

impl From<LibrarySort> for pplay_core::Sort {
    fn from(sort: LibrarySort) -> Self {
        match sort {
            LibrarySort::LastWatched => pplay_core::Sort::LastWatched,
            LibrarySort::Name => pplay_core::Sort::Name,
            LibrarySort::NameReversed => pplay_core::Sort::NameReverse,
            LibrarySort::TimesWatched => pplay_core::Sort::TimesWatched,
            LibrarySort::Watched => pplay_core::Sort::Watched,
            LibrarySort::NotWatched => pplay_core::Sort::NotWatched,
        }
    }
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Library {
    /// `None` for every type.
    pub r#type: Option<String>,
    #[serde(default)]
    pub types: Vec<Option<String>>,
    /// `None` until it was asked for.
    pub sort: Option<LibrarySort>,
    #[serde(default)]
    pub sorts: Vec<LibrarySort>,
    #[serde(default)]
    pub items: Arc<Vec<KeptTitle>>,
    #[serde(default)]
    pub more: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Title {
    pub id: String,
    pub r#type: String,
    pub state: LoadState,
    pub problem: Option<String>,
    /// No add-on that comes before the one that `details` are from still has to answer, so they stay.
    #[serde(default = "yes")]
    pub settled: bool,
    /// Known once `state` is `Ready`.
    pub details: Option<Details>,
}

fn yes() -> bool { true }

impl Default for Title {
    fn default() -> Title { Title { id: String::new(), r#type: String::new(), state: LoadState::Waiting, problem: None, settled: true, details: None } }
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub name: String,
    #[serde(default, deserialize_with = "lenient::one")]
    pub poster: Option<Url>,
    pub shape: PosterShape,
    #[serde(default, deserialize_with = "lenient::one")]
    pub background: Option<Url>,
    #[serde(default, deserialize_with = "lenient::one")]
    pub logo: Option<Url>,
    pub description: Option<String>,
    pub release: Option<String>,
    /// When it came out or will.
    #[serde(default, with = "since_1970::maybe")]
    pub released: Option<Date>,
    pub runtime: Option<String>,
    pub rating: Option<String>,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    /// Where it was made, as its catalogue names them. The first counts most.
    #[serde(default)]
    pub countries: Vec<String>,
    pub in_library: bool,
    pub watched: bool,
    /// The film or episode the viewer was last at, and how far into it, from 0 to 1.
    pub last_video: Option<String>,
    pub progress: f64,
    /// What is left of it, in seconds, once its length is known.
    pub left: Option<f64>,
    /// What its sources are asked for when there is no episode to choose.
    pub default_video: Option<String>,
    /// A page with its trailer.
    #[serde(default, deserialize_with = "lenient::one")]
    pub trailer: Option<Url>,
    pub videos: Vec<Episode>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Episode {
    pub id: String,
    pub title: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    #[serde(default, with = "since_1970::maybe")]
    pub released: Option<Date>,
    pub overview: Option<String>,
    #[serde(default, deserialize_with = "lenient::one")]
    pub thumbnail: Option<Url>,
    pub watched: bool,
    pub upcoming: bool,
    /// Its number from the first episode of the series on, for anime with more than one season. AnimeCounts adds it.
    pub overall: Option<i64>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sources {
    /// The film or episode these are for.
    pub video: String,
    pub groups: Vec<SourceGroup>,
    /// The source the viewer used before, or its match for the next episode.
    pub last: Option<String>,
    /// Whether there is such a source isn't known yet.
    #[serde(default)]
    pub last_waits: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct SourceGroup {
    /// The add-on's address. It can hold a key, so it is never logged.
    pub id: String,
    pub addon: String,
    pub state: LoadState,
    pub problem: Option<String>,
    pub items: Vec<Source>,
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    #[default]
    Link,
    Torrent,
    /// Opens in another app or in the browser.
    Page,
    /// Needs a server PPlay doesn't have, such as an archive.
    Unsupported,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub id: String,
    pub kind: SourceKind,
    pub name: Option<String>,
    pub description: Option<String>,
    pub file: Option<String>,
    pub size: Option<i64>,
    /// The torrents it is from, as far as it says.
    #[serde(default)]
    pub hashes: Vec<String>,
    /// The page to open, for a source that plays elsewhere.
    #[serde(default, deserialize_with = "lenient::one")]
    pub page: Option<Url>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Gift {
    Rows,
    Details,
    Sources,
    Subtitles,
}

impl Gift {
    pub const ALL: [Gift; 4] = [Gift::Rows, Gift::Details, Gift::Sources, Gift::Subtitles];
}

/// Its address tells it apart from every other.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    /// The address it was added from. It can hold a key, so it is never logged.
    pub url: String,
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "lenient::one")]
    pub logo: Option<Url>,
    pub types: Vec<String>,
    /// Comes with the account and can't be removed.
    pub fixed: bool,
    /// Has settings on a page of its own.
    pub configurable: bool,
    /// Does nothing until those settings are filled in.
    pub must_configure: bool,
    #[serde(default)]
    pub gives: Vec<Gift>,
    /// Every account begins with it.
    #[serde(default)]
    pub official: bool,
    /// What it calls itself. Two with other settings have the same.
    pub manifest_id: Option<String>,
}

impl Addon {
    /// It has films or series that play. Everyone begins with a few add-ons that say so too, but one only has links to other
    /// services, one a handful of very old films, and one what Stremio's own app finds on a computer.
    pub fn has_much_to_play(&self) -> bool {
        self.gives.contains(&Gift::Sources)
            && !["://watchhub.strem.io/", "://caching.stremio.net/publicdomainmovies", "://127.0.0.1:11470/"].iter().any(|one| self.url.contains(one))
    }

    /// Its logo where that can be shown. Many small add-ons have Stremio's for want of their own, and nothing is asked of a
    /// computer at home for a picture.
    pub fn shown_logo(&self) -> Option<&Url> {
        let logo = self.logo.as_ref().filter(|logo| logo.scheme() == "https")?;
        let host = logo.host_str()?;
        let is_stremios = ["strem.io", "stremio.com", "stremio.net"]
            .iter().any(|own| host == *own || host.strip_suffix(own).is_some_and(|rest| rest.ends_with('.')));
        (!crate::settings::invitation::is_at_home(host) && !is_stremios).then_some(logo)
    }
}

/// An add-on looked up by its address, before it is added.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct AddonFound {
    pub url: String,
    pub state: LoadState,
    pub problem: Option<String>,
    pub addon: Option<Addon>,
    pub installed: bool,
}

/// A list of add-ons that can be added, and the other lists there are.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Shop {
    pub lists: Vec<Choice>,
    pub state: LoadState,
    pub problem: Option<String>,
    pub items: Vec<ShopItem>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ShopItem {
    pub addon: Addon,
    /// It is one of the viewer's own.
    pub installed: bool,
}

/// What the player needs for the source that was chosen.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Playback {
    pub source: String,
    pub kind: SourceKind,
    #[serde(default, deserialize_with = "lenient::one")]
    pub url: Option<Url>,
    /// Pairs of a name and a value.
    pub headers: Vec<Vec<String>>,
    pub torrent: Option<PlaybackTorrent>,
    pub name: Option<String>,
    pub episode_name: Option<String>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    /// Where to start, in seconds. It moves along while the film plays.
    pub start: f64,
    pub subtitles: Vec<PlaybackSubtitle>,
    /// Add-ons are still looking for more subtitles.
    pub seeks_subtitles: bool,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PlaybackTorrent {
    pub hash: String,
    pub file: Option<i64>,
    pub trackers: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PlaybackSubtitle {
    #[serde(default, deserialize_with = "lenient::one")]
    pub url: Option<Url>,
    pub language: String,
    pub label: Option<String>,
    /// The add-on that found it. `None` if it came with the source.
    pub addon: Option<String>,
}

/// The source that plays, asked for once more because its link may have run out.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Renewed {
    /// As it was called when it began to play.
    pub source: String,
    /// `Loading`, then `Ready` with the same file at an address of now, or `Empty` if the add-on no longer has it.
    pub state: LoadState,
    pub playback: Option<Playback>,
}

/// What it takes to keep a source on the device, and to play it from there.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    #[serde(flatten)]
    pub playback: Playback,
    pub file: Option<String>,
    pub size: Option<i64>,
    /// Where add-ons answer with more subtitles for it.
    #[serde(deserialize_with = "lenient::all")]
    pub more_subtitles: Vec<Url>,
    /// For the command `PlaySaved`.
    pub saved: String,
}

/// Something that failed in the background.
#[derive(Clone, Debug, PartialEq)]
pub struct CoreNotice {
    pub kind: NoticeKind,
    /// The reason, from the account service or the network. English only.
    pub message: String,
    /// `None` for what the core doesn't know, and for everything but signing in.
    pub reason: Option<Reason>,
}

/// What failed, and why the viewer couldn't be signed in. The core says both.
pub use pplay_core::{NoticeKind, Reason};

impl From<&pplay_core::Notice> for CoreNotice {
    fn from(notice: &pplay_core::Notice) -> CoreNotice { CoreNotice { kind: notice.kind, message: notice.message.clone(), reason: notice.reason } }
}
