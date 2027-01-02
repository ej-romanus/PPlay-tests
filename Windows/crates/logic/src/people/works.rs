//! What someone played in, directed and created.

use super::Wikidata;
use crate::anime::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::{Poster, PosterShape, Url};
use crate::pictures::usual;
use pplay_base::dates::Date;
use pplay_base::{kept_enum, places, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::Path;
use std::rc::Rc;

kept_enum!(pub enum Job { Played = "played", Directed = "directed", Created = "created" });

/// A film or series as Wikidata knows it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Work {
    /// IMDb's number.
    pub id: String,
    /// "movie" or "series", as the add-ons say.
    pub r#type: String,
    pub name: String,
    /// When it first came out, as "1999-03-31".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
    /// `None` where nobody in particular is meant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
    /// In how many languages Wikipedia writes about it. Nothing else there says how well known it is.
    pub fame: i64,
}

impl Work {
    pub fn year(&self) -> Option<String> { self.day.as_ref().map(|day| day.chars().take(4).collect()) }

    pub fn poster(&self) -> Poster {
        Poster {
            id: self.id.clone(), r#type: self.r#type.clone(), name: self.name.clone(), poster: usual("poster", &self.id), shape: PosterShape::Poster,
            release: self.year(), ..Poster::default()
        }
    }

    pub fn read(answer: &[u8]) -> Option<Vec<Work>> { Some(Wikidata::rows(answer)?.iter().filter_map(Work::of).collect()) }

    pub fn of(row: &FxHashMap<String, String>) -> Option<Work> {
        let text = |name: &str| row.get(name).map(String::as_str);
        let id = text("imdb").filter(|id| Wikidata::is_title(id))?;
        Some(Work {
            id: id.to_owned(),
            r#type: text("type").unwrap_or("movie").to_owned(),
            name: text("called")?.to_owned(),
            day: Wikidata::day(text("first")),
            job: text("job").and_then(Job::from_raw),
            fame: text("fame").and_then(|fame| fame.parse().ok()).unwrap_or(0),
        })
    }
}

pub struct Works { known: KeptAnswers<Vec<Work>> }

pplay_base::shared!(Works);

impl Works {
    const DAY: f64 = 24.0 * 60.0 * 60.0;

    fn new() -> Works { Works::with(places::cache(), PublicList::live(), Rc::new(Date::now)) }

    pub fn with(folder: impl AsRef<Path>, fetch: Fetch, now: Now) -> Works {
        Works {
            known: KeptAnswers::new(folder.as_ref().join("Works.json"), 80, fetch, now, Work::read, None, |works| {
                if works.is_empty() { 2.0 * Works::DAY } else { 14.0 * Works::DAY }
            }),
        }
    }

    /// `None` when nobody answered.
    pub async fn of(&self, person: &str) -> Option<Vec<Work>> { self.known.value(person, Works::address(person)?).await }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.known.flush().await }

    /// Of everything that is a film (Q11424) or a series (Q5398426) or a kind of one, which leaves out single episodes and games.
    /// P577 is when a film came out, P580 when a series began.
    pub fn address(person: &str) -> Option<Url> {
        let person = Wikidata::number(Some(person))?;
        Wikidata::address(&format!(
            "SELECT ?imdb ?type ?job (SAMPLE(?name) AS ?called) (MIN(?day) AS ?first) (MAX(?links) AS ?fame) WHERE {{ \
             {{ ?title wdt:P161|wdt:P725 wd:{person}. BIND(\"played\" AS ?job) }} UNION {{ ?title wdt:P57 wd:{person}. BIND(\"directed\" AS ?job) }} \
             UNION {{ ?title wdt:P170 wd:{person}. BIND(\"created\" AS ?job) }} \
             VALUES (?class ?type) {{ (wd:Q11424 \"movie\") (wd:Q5398426 \"series\") }} \
             ?title wdt:P31/wdt:P279* ?class; wdt:P345 ?imdb; wikibase:sitelinks ?links; rdfs:label ?name. FILTER(LANG(?name) IN (\"en\",\"mul\")) \
             OPTIONAL {{ ?title wdt:P577|wdt:P580 ?day }} }} GROUP BY ?imdb ?type ?job ORDER BY DESC(?fame) LIMIT 300"))
    }
}

/// The rows of a person's page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkRows { pub rows: Vec<WorkRow> }

/// Its name is also its id.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkRow { pub name: String, pub posters: Vec<Poster> }

impl WorkRows {
    const MOST_KNOWN: usize = 12;
    /// With fewer in all, the best known ones would be the same again.
    const WORTH_CHOOSING: usize = 8;

    /// - `today`: as "2026-12-26". Nobody can watch what isn't out by then.
    pub fn new(works: &[Work], today: &str) -> WorkRows {
        let works: Vec<&Work> = works.iter().filter(|work| work.day.as_deref().is_none_or(|day| day <= today)).collect();
        let mut rows = WorkRows::default();
        if works.iter().map(|work| work.id.as_str()).collect::<FxHashSet<_>>().len() >= WorkRows::WORTH_CHOOSING {
            let mut known = works.clone();
            known.sort_by_key(|work| (Reverse(work.fame), work.id.as_str()));
            rows.add(tr!("Best known for"), known, WorkRows::MOST_KNOWN);
        }
        let newest = |job: Job, r#type: Option<&str>| {
            let mut some: Vec<&Work> = works.iter().copied().filter(|work| work.job == Some(job) && r#type.is_none_or(|one| one == work.r#type)).collect();
            some.sort_by_key(|work| Reverse((work.day.as_deref().unwrap_or_default(), work.fame)));
            some
        };
        rows.add(tr!("Films"), newest(Job::Played, Some("movie")), usize::MAX);
        rows.add(tr!("Series"), newest(Job::Played, Some("series")), usize::MAX);
        rows.add(tr!("Directed"), newest(Job::Directed, None), usize::MAX);
        rows.add(tr!("Created"), newest(Job::Created, None), usize::MAX);
        rows
    }

    /// Each title once, and not more than `most`.
    fn add(&mut self, name: String, works: Vec<&Work>, most: usize) {
        let mut seen = FxHashSet::default();
        let posters: Vec<Poster> = works.into_iter().filter(|work| seen.insert(work.id.as_str())).take(most).map(Work::poster).collect();
        if !posters.is_empty() { self.rows.push(WorkRow { name, posters }) }
    }
}
