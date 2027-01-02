//! What MyAnimeList and IMDb call an episode.

use std::rc::Rc;

use serde_json::{Map, Value};

use super::skip_lists::objects;
use super::{SkipList, VideoNumber};
use crate::anime::Site;
use crate::core::Url;
use crate::platform::Later;

/// Asks an address for JSON, and gives nothing when there is none.
pub type AskJson = Rc<dyn Fn(Url) -> Later<Option<Value>>>;

/// What MyAnimeList and IMDb call an episode. Seasons there are often split, each part counting from one.
#[derive(Clone)]
pub struct AnimeNumbers { pub json: AskJson }

#[derive(Clone, Debug, PartialEq)]
pub struct FoundNumbers {
    /// MyAnimeList's number, or 0.
    pub anime: i64,
    pub episode: i64,
    /// The same episode on IMDb, for a title that is only known by another number.
    pub imdb: Option<VideoNumber>,
}

type Entry = Map<String, Value>;
const ROOT: &str = "https://arm.haglund.dev/api/v2/";

impl AnimeNumbers {
    pub async fn find(&self, video: &VideoNumber) -> Option<FoundNumbers> {
        let episode = video.episode.filter(|episode| *episode > 0)?;
        match video.site {
            Site::Imdb | Site::Tmdb => {
                let (list, season) = (if video.site == Site::Imdb { "imdb" } else { "themoviedb" }, video.season.unwrap_or(1));
                let parts = shows(self.get(&format!("{list}?id={}", video.number)).await.as_ref(), season);
                let first = parts.first()?;
                let imdb = if video.site == Site::Tmdb { text(first, "imdb") } else { None };
                let title = imdb.map(|imdb| VideoNumber { site: Site::Imdb, number: imdb, ..video.clone() });
                let episode = if parts.len() == 1 { counted(video, episode, first) } else { episode };
                let (anime, place) = self.part(&parts, episode).await;
                Some(FoundNumbers { anime, episode: place, imdb: title })
            }
            Site::Kitsu | Site::Mal | Site::Anilist | Site::Anidb => {
                let entry = self.entry(video).await.unwrap_or_default();
                let anime = if video.site == Site::Mal { video.number.parse().unwrap_or(0) } else { number(&entry, "myanimelist") };
                let mut found = FoundNumbers { anime, episode, imdb: None };
                let season = number(&entry, "thetvdb-season");
                let Some(imdb) = text(&entry, "imdb").filter(|_| season > 0) else { return Some(found) };
                let parts = shows(self.get(&format!("imdb?id={imdb}")).await.as_ref(), season);
                let Some(before) = self.episodes_before(anime, &parts).await else { return Some(found) };
                found.imdb = Some(VideoNumber { site: Site::Imdb, number: imdb, season: Some(season), episode: Some(episode + before), ..video.clone() });
                Some(found)
            }
        }
    }

    /// A film's number on IMDb, with "tt" in front.
    pub async fn film(&self, video: &VideoNumber) -> Option<String> {
        let entry = match video.site {
            Site::Imdb => return Some(video.number.clone()),
            Site::Tmdb => {
                let found = self.get(&format!("themoviedb?id={}", video.number)).await?;
                objects(&found)?.into_iter().find(|entry| entry.get("media").and_then(Value::as_str) == Some("MOVIE"))?.clone()
            }
            Site::Kitsu | Site::Mal | Site::Anilist | Site::Anidb => self.entry(video).await?,
        };
        text(&entry, "imdb")
    }

    async fn entry(&self, video: &VideoNumber) -> Option<Entry> {
        let source = if video.site == Site::Mal { "myanimelist" } else { video.site.raw() };
        match self.get(&format!("ids?source={source}&id={}", video.number)).await { Some(Value::Object(entry)) => Some(entry), _ => None }
    }

    async fn get(&self, path: &str) -> Option<Value> { (self.json)(Url::parse(&format!("{ROOT}{path}")).ok()?).await }

    async fn count(&self, entry: &Entry) -> i64 {
        let kitsu = number(entry, "kitsu");
        if kitsu <= 0 { return 0 }
        let Ok(address) = Url::parse(&format!("https://kitsu.io/api/edge/anime/{kitsu}?fields%5Banime%5D=episodeCount")) else { return 0 };
        let found = (self.json)(address).await;
        found.as_ref().and_then(|found| found.get("data")?.get("attributes")?.as_object()).map_or(0, |attributes| number(attributes, "episodeCount"))
    }

    /// Which part of a split season an episode is in, and its number there.
    async fn part(&self, parts: &[Entry], mut episode: i64) -> (i64, i64) {
        for (at, entry) in parts.iter().enumerate() {
            if episode <= 0 { continue }
            let anime = number(entry, "myanimelist");
            if at == parts.len() - 1 { return (anime, episode) }
            let count = self.count(entry).await;
            if count < 1 { return if at == 0 && episode > 13 { (0, 0) } else { (anime, episode) } }
            if episode <= count { return (anime, episode) }
            episode -= count;
        }
        (0, 0)
    }

    /// How many episodes the parts of the season before this one have. `None` if that isn't known.
    async fn episodes_before(&self, anime: i64, parts: &[Entry]) -> Option<i64> {
        let mut sum = 0;
        for entry in parts {
            if number(entry, "myanimelist") == anime { return Some(sum) }
            let count = self.count(entry).await;
            if count <= 0 { return None }
            sum += count;
        }
        None
    }
}

/// Whatever doesn't fit isn't a number of theirs.
fn number(entry: &Entry, name: &str) -> i64 { SkipList::number(entry.get(name)).filter(|number| number.abs() < 1e12).map_or(0, |number| number as i64) }
fn text(entry: &Entry, name: &str) -> Option<String> { entry.get(name)?.as_str().map(str::to_owned) }

/// The parts of a season in the order they were shown.
fn shows(json: Option<&Value>, season: i64) -> Vec<Entry> {
    let mut all = json.and_then(objects).unwrap_or_default();
    all.retain(|entry| number(entry, "myanimelist") > 0 && matches!(entry.get("media").and_then(Value::as_str), Some("TV" | "ONA")));
    let mut parts: Vec<Entry> = all.iter().filter(|entry| number(entry, "thetvdb-season") == season).map(|entry| (*entry).clone()).collect();
    if parts.is_empty() && all.len() == 1 { parts = vec![all[0].clone()] }        // one long run, such as One Piece
    parts.sort_by_key(|entry| number(entry, "myanimelist"));
    parts
}

/// A show listed as one long run is numbered without seasons.
fn counted(video: &VideoNumber, episode: i64, entry: &Entry) -> i64 {
    if !video.season.is_some_and(|season| season > 1 && number(entry, "thetvdb-season") != season) { return episode }
    if let Some(first) = video.first { return if first > 1 { episode } else { video.before.unwrap_or(0) + episode } }
    if episode > 100 { episode } else { 0 }
}
