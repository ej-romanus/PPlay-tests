//! Tells anime from other titles, and what the sites for it call it.

use super::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::Url;
use pplay_base::dates::Date;
use pplay_base::{kept_enum, places};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::rc::Rc;

/// What the id of a film or episode says by itself: which site counts this way, and the title's number there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AnimeNumber {
    pub site: Site,
    pub number: String,
    /// Sites for anime have a number for each season, so their ids don't tell it.
    pub season: Option<i64>,
}

kept_enum!(pub enum Site { Imdb = "imdb", Tmdb = "tmdb", Kitsu = "kitsu", Mal = "mal", Anilist = "anilist", Anidb = "anidb" });

impl Site {
    /// It lists hardly anything else.
    pub fn is_for_anime(self) -> bool { !matches!(self, Site::Imdb | Site::Tmdb) }
}

impl AnimeNumber {
    /// Takes "tt2560140:3:5", "tt5311514", "kitsu:7442:5" and "tmdb:1429:3:5". Other ids can say more about the viewer than
    /// about the title, so they are nothing here.
    pub fn of(id: &str) -> Option<AnimeNumber> {
        let mut parts: Vec<&str> = id.split(':').collect();
        let (site, number) = if parts[0].starts_with("tt") {
            if !is_number(&parts[0][2..]) { return None }
            (Site::Imdb, parts.remove(0))
        } else {
            let site = Site::from_raw(parts[0]).filter(|site| *site != Site::Imdb && parts.len() > 1 && is_number(parts[1]))?;
            parts.remove(0);
            (site, parts.remove(0))
        };
        let season = if !site.is_for_anime() && parts.len() == 2 { parts[0].parse().ok() } else { None };
        Some(AnimeNumber { site, number: number.to_owned(), season })
    }

    /// The same for every episode of a title.
    pub fn key(&self) -> String { format!("{}:{}", self.site.raw(), self.number) }
}

fn is_number(text: &str) -> bool { (1..=12).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()) }

/// One season or film, as sites for anime count them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct AnimeEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anilist: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mal: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kitsu: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
    /// "TV", "MOVIE", "OVA", "ONA" or "SPECIAL".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    /// Its season on TheTVDB, which IMDb mostly counts like. `None` for a film, and for a series in one long run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
}

/// Tells whether a title is anime, and what the sites for anime call it. The numbers come from arm.haglund.dev, an open list,
/// and stay on this device for a week.
#[derive(Clone)]
pub struct AnimeIndex { answers: KeptAnswers<Vec<AnimeEntry>> }

pplay_base::shared!(AnimeIndex);

impl AnimeIndex {
    const WEEK: f64 = 7.0 * 24.0 * 60.0 * 60.0;

    fn new() -> AnimeIndex { AnimeIndex::with(places::cache().join("AnimeIndex.json"), PublicList::live(), Rc::new(Date::now)) }

    pub fn with(file: PathBuf, fetch: Fetch, now: Now) -> AnimeIndex {
        AnimeIndex { answers: KeptAnswers::new(file, 1000, fetch, now, AnimeIndex::read, None, |_| AnimeIndex::WEEK) }
    }

    /// Also without a connection, once the title was asked about.
    /// - `video`: the id of a film or episode.
    /// - `genres`: the title's own. Without them, nothing is asked about ids that say nothing by themselves, and "no" can also
    ///   mean that it isn't known.
    pub async fn is_anime(&self, video: &str, genres: &[String]) -> bool {
        match AnimeNumber::of(video) {
            None => false,
            Some(number) if number.site.is_for_anime() => true,
            Some(_) => self.entries(video, genres).await.is_some_and(|entries| !entries.is_empty()),
        }
    }

    /// Every season and film that shares the title's number. Empty for what isn't anime, `None` when that isn't known.
    pub async fn entries(&self, video: &str, genres: &[String]) -> Option<Vec<AnimeEntry>> {
        let Some(number) = AnimeNumber::of(video) else { return Some(Vec::new()) };
        // The list needn't hear of every film that someone opens.
        if !number.site.is_for_anime() {
            if genres.is_empty() { return self.answers.known(&number.key()).await }
            if !AnimeIndex::is_drawn(genres) { return Some(Vec::new()) }
        }
        self.answers.value(&number.key(), AnimeIndex::address(&number)?).await
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.answers.flush().await }

    pub fn is_drawn(genres: &[String]) -> bool { genres.iter().any(|genre| ["animation", "anime", "animated"].contains(&genre.to_lowercase().as_str())) }

    fn address(number: &AnimeNumber) -> Option<Url> {
        let (id, site) = (&number.number, number.site.raw());
        let query = match number.site {
            Site::Imdb => format!("imdb?id={id}"),
            Site::Tmdb => format!("themoviedb?id={id}"),
            Site::Mal => format!("ids?source=myanimelist&id={id}"),
            Site::Kitsu | Site::Anilist | Site::Anidb => format!("ids?source={site}&id={id}"),
        };
        Url::parse(&format!("https://arm.haglund.dev/api/v2/{query}&include=anilist,myanimelist,kitsu,imdb,media,thetvdb-season")).ok()
    }

    /// A list, one entry, or `null` for a title that isn't there.
    pub fn read(answer: &[u8]) -> Option<Vec<AnimeEntry>> {
        let list = match serde_json::from_slice(answer).ok()? {
            Value::Null => return Some(Vec::new()),
            Value::Array(list) => list,
            Value::Object(one) => vec![Value::Object(one)],
            _ => return None,
        };
        let text = |entry: &Value, key: &str| entry[key].as_str().map(str::to_owned);
        Some(list.iter().filter(|entry| entry.is_object()).map(|entry| AnimeEntry {
            anilist: entry["anilist"].as_i64(), mal: entry["myanimelist"].as_i64(), kitsu: entry["kitsu"].as_i64(), imdb: text(entry, "imdb"),
            media: text(entry, "media").map(|media| media.to_uppercase()), season: entry["thetvdb-season"].as_i64().filter(|season| *season > 0),
        }).collect())
    }
}
