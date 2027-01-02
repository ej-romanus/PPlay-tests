//! A part of a film that a viewer may not want to see, and how the lists of skip times know a film.

use pplay_base::{kept_enum, tr};

use crate::anime::Site;
use crate::core::Episode;
use crate::shell::TitleRef;

kept_enum!(pub enum SkipKind { Opening = "opening", Recap = "recap", Credits = "credits", Preview = "preview" });

impl SkipKind {
    /// As the timeline says it.
    pub fn name(self) -> String {
        match self {
            SkipKind::Opening => tr!("Intro"),
            SkipKind::Recap => tr!("Recap"),
            SkipKind::Credits => tr!("Credits"),
            SkipKind::Preview => tr!("Preview"),
        }
    }

    /// "Skip intro"
    pub fn skip(self) -> String {
        match self {
            SkipKind::Opening => tr!("Skip intro"),
            SkipKind::Recap => tr!("Skip recap"),
            SkipKind::Credits => tr!("Skip credits"),
            SkipKind::Preview => tr!("Skip preview"),
        }
    }

    /// "Go back to the opening"
    pub fn go_back(self) -> String {
        match self {
            SkipKind::Opening => tr!("Back to the intro"),
            SkipKind::Recap => tr!("Back to the recap"),
            SkipKind::Credits => tr!("Back to the credits"),
            SkipKind::Preview => tr!("Back to the preview"),
        }
    }

    /// Where in an episode it belongs.
    pub fn is_late(self) -> bool { self == SkipKind::Credits || self == SkipKind::Preview }
}

/// A part of a film that a viewer may not want to see, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkipPart {
    pub kind: SkipKind,
    pub start: f64,
    pub end: f64,
    /// Which list it is from. Chapters have none.
    pub source: &'static str,
    /// How far to believe that list: 1 is fully.
    pub weight: f64,
    /// Sure enough to skip without being asked. Otherwise there is only the button.
    pub is_sure: bool,
    /// Two lists say so, or the film's own chapters. Then even the rest of an episode can be left out for it.
    pub is_agreed: bool,
    /// The opening or ending has something of the story in it.
    pub is_mixed: bool,
}

impl SkipPart {
    pub fn new(kind: SkipKind, start: f64, end: f64) -> SkipPart {
        SkipPart { kind, start, end, source: "", weight: 1.0, is_sure: false, is_agreed: false, is_mixed: false }
    }

    pub fn length(&self) -> f64 { self.end - self.start }
    pub fn overlaps(&self, other: &SkipPart) -> bool { self.start < other.end && other.start < self.end }
}

/// How the lists of skip times know a film or episode. Only this and the length ever goes to them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VideoNumber {
    pub site: Site,
    /// With "tt" in front for IMDb.
    pub number: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub is_series: bool,
    /// How many episodes the seasons before this one have, and the number of this season's first. For lists that count on
    /// from season to season.
    pub before: Option<i64>,
    pub first: Option<i64>,
}

impl VideoNumber {
    pub fn of(title: &TitleRef, video: Option<&str>) -> Option<VideoNumber> { VideoNumber::among(title, video, &[]) }

    /// `None` for a title that only its add-on knows.
    pub fn among(title: &TitleRef, video: Option<&str>, episodes: &[Episode]) -> Option<VideoNumber> {
        // An add-on can have ids of its own for its titles, and IMDb's for the episodes.
        let mut known = match (video.and_then(read), read(&title.id)) {
            (Some(one), Some(other)) if other.site == Site::Imdb && one.site != Site::Imdb => other,
            (one, other) => one.or(other)?,
        };
        known.is_series = title.is_series();
        if let Some(episode) = episodes.iter().find(|episode| Some(episode.id.as_str()) == video) {
            known.season = episode.season.or(known.season);
            known.episode = episode.episode.or(known.episode);
        }
        if let Some(season) = known.season.filter(|season| *season > 0) {
            known.before = Some(episodes.iter().filter(|episode| (1..season).contains(&episode.season.unwrap_or(0))).count() as i64);
            known.first = episodes.iter().filter(|episode| episode.season == Some(season)).filter_map(|episode| episode.episode).min();
        }
        Some(known)
    }

    pub fn is_anime(&self) -> bool { self.site.is_for_anime() }
}

/// "tt0903747:1:2", "tmdb:1396:1:2" and "kitsu:7442:5".
fn read(id: &str) -> Option<VideoNumber> {
    let parts: Vec<&str> = id.split(':').filter(|part| !part.is_empty()).collect();
    let (first, rest) = parts.split_first()?;
    let number = |site: Site, number: &str, season: Option<i64>, episode: Option<i64>| {
        Some(VideoNumber { site, number: number.to_owned(), season, episode, is_series: false, before: None, first: None })
    };
    let both = |parts: &[&str]| match parts { [_, season, episode] => (season.parse().ok(), episode.parse().ok()), _ => (None, None) };
    if first.strip_prefix("tt").is_some_and(|digits| !digits.is_empty() && digits.chars().all(char::is_numeric)) {
        let (season, episode) = both(&parts);
        return number(Site::Imdb, first, season, episode);
    }
    let site = Site::from_raw(first).filter(|site| *site != Site::Imdb)?;
    let own = rest.first().filter(|own| own.parse::<i64>().is_ok())?;
    if site == Site::Tmdb { let (season, episode) = both(rest); return number(site, own, season, episode) }
    // Every season is a title of its own there.
    number(site, own, None, if rest.len() >= 2 { rest.last().and_then(|last| last.parse().ok()) } else { None })
}
