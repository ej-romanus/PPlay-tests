//! What comes after an anime.

use super::{AnimeIndex, AnimeNumber, Fetch, KeptAnswers, Now, PublicList, Site};
use crate::core::Url;
use pplay_base::{Date, places};
use serde_json::Value;
use std::path::PathBuf;
use std::rc::Rc;

/// Finds the season that comes after an anime, on sites that list every season by itself. The order comes from Kitsu, and stays
/// on this device for a while.
#[derive(Clone)]
pub struct AnimeSequel {
    /// Kitsu's number of the season after another, or 0 where there is none.
    answers: KeptAnswers<i64>,
    index: AnimeIndex,
}

pplay_base::shared!(AnimeSequel);

const DAY: f64 = 24.0 * 60.0 * 60.0;

impl AnimeSequel {
    fn new() -> AnimeSequel { AnimeSequel::with(places::cache().join("AnimeSequels.json"), PublicList::live(), AnimeIndex::shared().clone(),
        Rc::new(Date::now)) }

    pub fn with(file: PathBuf, fetch: Fetch, index: AnimeIndex, now: Now) -> AnimeSequel {
        AnimeSequel { index, answers: KeptAnswers::new(file, 500, fetch, now, AnimeSequel::read, None, |next| if *next == 0 { 2.0 * DAY } else { 30.0 * DAY }) }
    }

    /// Whether the title's id can have one to look for. IMDb and TMDB keep all seasons together.
    pub fn can_follow(title: &str) -> bool { AnimeNumber::of(title).is_some_and(|number| matches!(number.site, Site::Kitsu | Site::Mal | Site::Anilist)) }

    /// The series that goes on where this one ends, as the same site calls it. `None` if there is none, or nobody can say.
    /// - `title`: the id of a series, such as "kitsu:7442".
    pub async fn after(&self, title: &str) -> Option<String> {
        let number = AnimeNumber::of(title).filter(|_| AnimeSequel::can_follow(title))?;
        let kitsu = self.kitsu(&number).await?;
        let next = self.answers.value(&format!("kitsu:{kitsu}"), AnimeSequel::address(kitsu)?).await.filter(|next| *next > 0)?;
        if number.site == Site::Kitsu { return Some(format!("kitsu:{next}")) }
        let entry = self.index.entries(&format!("kitsu:{next}"), &[]).await?.into_iter().next()?;
        let own = if number.site == Site::Mal { entry.mal } else { entry.anilist };
        Some(format!("{}:{}", number.site.raw(), own?))
    }

    async fn kitsu(&self, number: &AnimeNumber) -> Option<i64> {
        if number.site == Site::Kitsu { return number.number.parse().ok() }
        self.index.entries(&number.key(), &[]).await?.first()?.kitsu
    }

    fn address(kitsu: i64) -> Option<Url> {
        Url::parse(&format!("https://kitsu.io/api/edge/anime/{kitsu}/media-relationships?filter%5Brole%5D=sequel&include=destination&fields%5Banime%5D=subtype")).ok()
    }

    /// The first that is a series. A story that goes on in a film is left to the viewer.
    pub fn read(answer: &[u8]) -> Option<i64> {
        let json: Value = serde_json::from_slice(answer).ok()?;
        json.get("data")?.as_array()?;
        let included = json["included"].as_array().filter(|all| all.iter().all(Value::is_object));
        let next = included.into_iter().flatten()
            .filter(|each| each["type"].as_str() == Some("anime") && matches!(each["attributes"]["subtype"].as_str(), Some("TV" | "ONA")))
            .find_map(|each| each["id"].as_str().and_then(|id| id.parse().ok()));
        Some(next.unwrap_or(0))
    }
}
