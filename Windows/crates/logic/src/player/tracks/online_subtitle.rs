//! Subtitle files on OpenSubtitles, and what the name of a film's file says about where it comes from.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use pplay_base::tr;
use rustc_hash::FxHashSet;
use serde_json::Value;

use crate::anime::Site;
use crate::core::{Url, address};
use crate::letterboxd::FilmName;
use crate::player::pattern::Pattern;
use crate::player::skips::VideoNumber;
use crate::player::{LinkParser, PlayerSubtitle};
use crate::title::{Field, Making, SourceText};

/// A subtitle file on OpenSubtitles, as Stremio's open list of them says it. That list needs no account and no key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineSubtitle {
    pub url: Url,
    /// As the site writes it, such as "eng" or "pob".
    pub language: String,
    /// What the file is called, which mostly says which copy of the film it was made for. Empty if it isn't known.
    pub name: String,
    /// Who made that copy.
    pub group: Option<String>,
}

impl OnlineSubtitle {
    /// Under which name the player lists what came from here.
    pub const SITE: &'static str = "OpenSubtitles";

    /// It also has the sounds, for someone who can't hear them.
    pub fn is_for_deaf(&self) -> bool {
        static DEAF: LazyLock<Pattern> = LazyLock::new(|| Pattern::exact(r"\b(SDH|HI|CC)\b"));
        DEAF.is_in(&self.name)
    }

    /// The name stays out of it: "Signs" and "Director's Cut" in the name of a film say nothing about its subtitles.
    pub fn for_player(&self) -> PlayerSubtitle {
        PlayerSubtitle {
            url: self.url.clone(), title: if self.is_for_deaf() { "SDH".to_owned() } else { String::new() }, language: self.language.clone(),
            addon: Some(OnlineSubtitle::SITE.to_owned()),
        }
    }

    /// Where the list of a film or an episode is. `None` for what isn't known by its number on IMDb.
    pub fn address(video: &VideoNumber) -> Option<Url> {
        if video.site != Site::Imdb { return None }
        let root = "https://opensubtitles-v3.strem.io/subtitles";
        if !video.is_series { return Url::parse(&format!("{root}/movie/{}.json", video.number)).ok() }
        Url::parse(&format!("{root}/series/{}%3A{}%3A{}.json", video.number, video.season?, video.episode?)).ok()
    }

    /// `None` for something that is no answer. A site can say anything, so only what can be used of it counts.
    pub fn read(answer: &[u8]) -> Option<Vec<OnlineSubtitle>> {
        let json: Value = serde_json::from_slice(answer).ok()?;
        let list = json.get("subtitles")?.as_array()?;
        let mut seen: FxHashSet<Url> = FxHashSet::default();
        Some(list.iter().take(2000).filter_map(|one| {
            let url = one.get("url")?.as_str().and_then(address)?;
            if !(["http", "https"].contains(&url.scheme()) && url.host_str().is_some() && seen.insert(url.clone())) { return None }
            let words = |key: &str| one.get(key).and_then(Value::as_str).unwrap_or_default().chars().take(200).collect::<String>().trim().to_owned();
            let (file, group) = (words("subtitleFileName"), words("releaseGroup"));
            Some(OnlineSubtitle {
                url, language: words("lang"), name: if file.is_empty() { words("movieReleaseName") } else { ReleaseName::without_ending(&file).to_owned() },
                group: if group.is_empty() { None } else { Some(group) },
            })
        }).collect())
    }
}

/// How well a subtitle file goes with the copy of the film that plays. Its lines come at the right time if it was made for the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubtitleMatch {
    Other,
    Unknown,
    /// Both are from a disc, or both from a streaming service.
    Alike,
    /// The same people made that copy.
    Same,
}

impl SubtitleMatch {
    /// For the list. `None` when there is nothing good to say.
    pub fn words(self) -> Option<String> {
        match self {
            SubtitleMatch::Same => Some(tr!("Made for this copy")),
            SubtitleMatch::Alike => Some(tr!("Made for a similar copy")),
            SubtitleMatch::Other | SubtitleMatch::Unknown => None,
        }
    }
}

/// Where a copy was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin { Disc, Web, Tv }

/// What the name of a film's file says about where it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseName {
    plain: String,
    /// Which cut of the film it is, if it says so.
    cut: BTreeSet<&'static str>,
    origin: Option<Origin>,
    group: Option<String>,
}

/// What to look for when only a file's name is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guess { pub name: String, pub season: Option<i64>, pub episode: Option<i64>, pub year: Option<i64> }

impl ReleaseName {
    /// - `file`: with or without its ending.
    pub fn new(file: &str) -> ReleaseName {
        let name = ReleaseName::without_ending(file);
        let small = name.to_lowercase();
        let cut = small.split(|letter: char| !letter.is_alphanumeric()).filter_map(|word| Some(match word {
            "extended" => "extended",
            "unrated" => "unrated",
            "uncut" => "uncut",
            "redux" => "redux",
            "director" | "directors" => "director",
            // "theatrical" is the usual one.
            _ => return None,
        })).collect();
        let origin = SourceText::new(Some(name), Field::File).making.and_then(|making| match making {
            Making::Disc | Making::Remux | Making::Encode | Making::CopyOfCopy => Some(Origin::Disc),
            Making::Web | Making::WebRip => Some(Origin::Web),
            Making::Tv => Some(Origin::Tv),
            Making::Dvd => None,
        });
        ReleaseName { plain: FilmName::plain(name), cut, origin, group: group(name).map(str::to_lowercase) }
    }

    pub fn fits(&self, subtitle: &OnlineSubtitle) -> SubtitleMatch {
        if subtitle.name.is_empty() { return SubtitleMatch::Unknown }
        let other = ReleaseName::new(&subtitle.name);
        if !self.plain.is_empty() && self.plain == other.plain { return SubtitleMatch::Same }
        // A longer or shorter cut never fits, whoever made it.
        if self.cut != other.cut { return SubtitleMatch::Other }
        if let (Some(mine), Some(theirs)) = (self.origin, other.origin) && mine != theirs { return SubtitleMatch::Other }
        // Some file names go on after the group, as in "DAA-HI", so the site's own word for it counts first.
        let maker = subtitle.group.as_ref().map(|group| group.to_lowercase()).or(other.group);
        if self.group.is_some() && maker == self.group { return SubtitleMatch::Same }
        if self.origin.is_some() && self.origin == other.origin { SubtitleMatch::Alike } else { SubtitleMatch::Unknown }
    }

    pub fn without_ending(file: &str) -> &str {
        let Some((before, ending)) = file.rsplit_once('.').filter(|(before, _)| !before.is_empty()) else { return file };
        let mut known = SourceText::ENDINGS.iter().chain(&["srt", "ass", "ssa", "vtt", "sub", "txt"]);
        if known.any(|known| ending.eq_ignore_ascii_case(known)) { before } else { file }
    }

    /// What to look for when only a file's name is known: "Big Buck Bunny" from "Big.Buck.Bunny.2008.1080p.mkv", with the episode if it says one.
    pub fn guess(file: &str) -> Guess {
        static EPISODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?:^|[ ._(\[-])s(\d{1,2})[ ._-]?e(\d{1,3})(?![0-9])"));
        static END: LazyLock<Pattern> =
            LazyLock::new(|| Pattern::new(r"[ ._(\[-]+(?:((?:19|20)\d\d)|\d{3,4}p|4k|uhd|bluray|web(?:-?dl|rip)?|hdtv|dvdrip|x26[45])(?![a-z0-9])"));
        let mut name = ReleaseName::without_ending(file);
        if let Some((_, rest)) = name.strip_prefix('[').and_then(|name| name.split_once(']')) { name = rest.trim_start() }
        let (mut season, mut episode, mut year) = (None, None, None);
        if let Some(found) = EPISODE.find(name) {
            let number = |group: usize| found.group(group, name).and_then(|number| number.parse::<i64>().ok());
            if let (Some(one), Some(other)) = (number(1), number(2)) { (season, episode, name) = (Some(one), Some(other), &name[..found.range().0]) }
        }
        // The year ends it, unless the title begins with one, and so does anything about the picture.
        if let Some(end) = END.find(name) {
            year = end.group(1, name).and_then(|year| year.parse().ok());
            name = &name[..end.range().0];
        }
        Guess { name: LinkParser::tidy(name).trim_matches([' ', '-', '(', '[']).to_owned(), season, episode, year }
    }
}

/// "Film.2014.1080p.BluRay.x264-GROUP", also with "[site]" behind it.
fn group(name: &str) -> Option<&str> {
    let at_end = |name: &str| -> Option<(usize, usize)> {
        let start = name.trim_end_matches(|letter: char| letter.is_ascii_alphanumeric()).len();
        (name[..start].ends_with('-') && (2..=20).contains(&(name.len() - start))).then_some((start, name.len()))
    };
    let found = at_end(name).or_else(|| {
        let inside = name.strip_suffix(']')?;
        let last = inside.rfind(']').map_or(0, |place| place + 1);
        inside[last..].match_indices('[').find_map(|(place, _)| at_end(&inside[..last + place]))
    })?;
    Some(&name[found.0..found.1])
}
