//! The films that belong together with one, in the order they came out.

use super::{Wikidata, Work};
use crate::anime::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::Url;
use crate::shell::TitleRef;
use pplay_base::dates::Date;
use pplay_base::{Signal, places};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

/// One of these groups, by Wikidata's number of it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Member { pub group: String, pub work: Work }

pub struct FilmOrder { known: KeptAnswers<Vec<Member>> }

pplay_base::shared!(FilmOrder);

impl FilmOrder {
    const DAY: f64 = 24.0 * 60.0 * 60.0;
    /// More than that is a whole world of films rather than a series to watch in order.
    pub const MOST: usize = 16;

    fn new() -> FilmOrder { FilmOrder::with(places::cache(), PublicList::live(), Rc::new(Date::now)) }

    pub fn with(folder: impl AsRef<Path>, fetch: Fetch, now: Now) -> FilmOrder {
        FilmOrder { known: KeptAnswers::new(folder.as_ref().join("FilmOrder.json"), 300, fetch, now, FilmOrder::read, None, |_| 21.0 * FilmOrder::DAY) }
    }

    /// With the film itself. Nothing for one that stands alone.
    pub async fn films(&self, title: &str, today: &str) -> Vec<Work> {
        let Some(address) = FilmOrder::address(title) else { return Vec::new() };
        self.known.value(title, address).await.map(|members| FilmOrder::order(&members, title, today)).unwrap_or_default()
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.known.flush().await }

    /// P179 is the series that something is a part of.
    pub fn address(title: &str) -> Option<Url> {
        if !Wikidata::is_title(title) { return None }
        Wikidata::address(&format!(
            "SELECT ?group ?imdb (SAMPLE(?name) AS ?called) (MIN(?day) AS ?first) WHERE {{ ?this wdt:P345 \"{title}\"; wdt:P179 ?group. \
             ?film wdt:P179 ?group; wdt:P31/wdt:P279* wd:Q11424; wdt:P345 ?imdb; wdt:P577 ?day; rdfs:label ?name. \
             FILTER(LANG(?name) IN (\"en\",\"mul\")) }} GROUP BY ?group ?imdb LIMIT 300"))
    }

    pub fn read(answer: &[u8]) -> Option<Vec<Member>> {
        let rows = Wikidata::rows(answer)?;
        Some(rows.iter().filter_map(|row| Some(Member { group: Wikidata::number(row.get("group").map(String::as_str))?, work: Work::of(row)? })).collect())
    }

    /// A film can be in several groups, such as three films that are part of nine. The largest that can be watched in a row counts.
    pub fn order(members: &[Member], title: &str, today: &str) -> Vec<Work> {
        let mut groups: BTreeMap<&str, Vec<&Work>> = BTreeMap::new();
        for member in members.iter().filter(|member| member.work.day.as_deref().is_some_and(|day| day <= today)) {
            groups.entry(&member.group).or_default().push(&member.work);
        }
        let mut best: Vec<&Work> = Vec::new();
        for group in groups.into_values() {
            if (2..=FilmOrder::MOST).contains(&group.len()) && group.len() > best.len() && group.iter().any(|work| work.id == title) { best = group }
        }
        best.sort_by_key(|work| (work.day.as_deref().unwrap_or_default(), work.id.as_str()));
        best.into_iter().cloned().collect()
    }
}

/// The row of them on a film's page.
#[derive(Default)]
pub struct FilmOrderRow { pub films: Signal<Vec<Work>> }

impl FilmOrderRow {
    /// Asked for again whenever the title is another one, or the connection comes or goes.
    pub async fn look(&self, order: &FilmOrder, title: &TitleRef) {
        if title.r#type != "movie" || self.films.peek_with(|films| !films.is_empty()) { return }
        let found = order.films(&title.id, &Date::now().iso_day()).await;
        if !found.is_empty() { self.films.set(found) }
    }

    /// Where the row begins: it is moved to the film itself when that wouldn't be in sight.
    pub fn first(films: &[Work], title: &str) -> Option<usize> { films.iter().position(|film| film.id == title).filter(|place| *place > 1) }
}
