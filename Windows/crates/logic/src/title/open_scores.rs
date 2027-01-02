//! Metacritic's scores as Wikidata knows them. Anyone may ask that open list without a key. It has nearly every well-known
//! film and few series.

use super::{Rating, RatingSite};
use crate::anime::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::Url;
use crate::people::Wikidata;
use pplay_base::dates::Date;
use pplay_base::places;
use std::path::PathBuf;
use std::rc::Rc;

pub struct OpenScores { answers: KeptAnswers<Vec<Rating>> }

pplay_base::shared!(OpenScores);

impl OpenScores {
    const DAY: f64 = 24.0 * 60.0 * 60.0;

    fn new() -> OpenScores { OpenScores::with(places::cache().join("OpenScores.json"), PublicList::live(), Rc::new(Date::now)) }

    pub fn with(file: PathBuf, fetch: Fetch, now: Now) -> OpenScores {
        // One that isn't there yet can come soon after a premiere.
        OpenScores {
            answers: KeptAnswers::new(file, 500, fetch, now, OpenScores::read, None, |scores| {
                if scores.is_empty() { 2.0 * OpenScores::DAY } else { 7.0 * OpenScores::DAY }
            }),
        }
    }

    /// - `id`: IMDb's, "tt0111161". Nothing else is ever asked about.
    pub async fn metacritic(&self, id: &str) -> Option<Rating> {
        if !Wikidata::is_title(id) { return None }
        self.answers.value(id, OpenScores::address(id)?).await?.into_iter().next()
    }

    /// P345 is the IMDb id, P444 a review's score, P447 who gave it, here Metacritic, and P585 when.
    fn address(id: &str) -> Option<Url> {
        Wikidata::address(&format!(
            "SELECT ?score WHERE {{ ?title wdt:P345 \"{id}\"; p:P444 ?review. ?review ps:P444 ?score; pq:P447 wd:Q150248. \
             MINUS {{ ?review wikibase:rank wikibase:DeprecatedRank }} OPTIONAL {{ ?review pq:P585 ?date }} }} ORDER BY DESC(?date) LIMIT 5"))
    }

    /// The newest one that is written as "82/100". `None` for what isn't an answer.
    pub fn read(answer: &[u8]) -> Option<Vec<Rating>> {
        Some(Wikidata::rows(answer)?.iter().filter_map(|row| {
            let mut parts = row.get("score")?.split('/').filter(|part| !part.is_empty()).map(str::trim);
            let (value, top, more) = (parts.next()?, parts.next()?, parts.next());
            let value = value.parse::<i64>().ok().filter(|value| top == "100" && more.is_none() && (1..=100).contains(value))?;
            Some(Rating { site: RatingSite::Metacritic, value: value.to_string() })
        }).take(1).collect())
    }
}
