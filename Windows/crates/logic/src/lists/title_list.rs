//! A public list of films and series on MDBList, such as "Letterboxd’s Top 500", and what is in it.

use super::loose::Loose;
use super::{ListWords, Rater};
use crate::core::{Poster, PosterShape, Url};
use crate::letterboxd::FilmName;
use crate::people::Wikidata;
use crate::pictures::usual;
use pplay_base::{kept_enum, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TitleList {
    /// Where MDBList has it: "lists/2236", or "lists/snoak/a24" for one whose address was pasted. No two have the same.
    pub path: String,
    pub name: String,
    /// Who keeps it there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// How many of each, once MDBList has counted them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub films: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<i64>,
    /// Of everything in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likes: Option<i64>,
    /// Of the first titles in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posters: Option<Vec<Url>>,
}

kept_enum!(pub enum ListKind { Films = "films", Series = "series" });

impl ListKind {
    /// What MDBList calls it.
    pub fn word(self) -> &'static str { if self == ListKind::Films { "movie" } else { "show" } }
    /// What the add-ons call it.
    pub fn r#type(self) -> &'static str { if self == ListKind::Films { "movie" } else { "series" } }
}

impl TitleList {
    /// By the address of its page there.
    pub fn of(owner: &str, slug: &str) -> TitleList {
        let name = slug.split('-').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
        let mut letters = name.chars();
        let name = letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default();
        TitleList { path: format!("lists/{owner}/{slug}"), name, owner: Some(owner.to_owned()), ..TitleList::default() }
    }

    pub fn count_of(&self, kind: ListKind) -> Option<i64> { if kind == ListKind::Films { self.films } else { self.series } }

    /// Those it may have, the one with the most first.
    pub fn kinds(&self) -> Vec<ListKind> {
        let mut kinds: Vec<ListKind> = ListKind::ALL.iter().copied().filter(|kind| self.count_of(*kind) != Some(0)).collect();
        if self.films.unwrap_or(0) < self.series.unwrap_or(0) { kinds.reverse() }
        kinds
    }

    /// Films and series. Seasons and episodes have no page of their own.
    pub fn size(&self) -> Option<i64> {
        if self.films.is_none() && self.series.is_none() { return self.count }
        Some(self.films.unwrap_or(0) + self.series.unwrap_or(0))
    }

    /// Where its titles have an order that says which is better, their places count.
    pub fn is_ranked(&self) -> bool {
        ListWords::plain(&self.name).iter().any(|word| ["top", "best", "greatest", "ranked", "ranking", "rated"].contains(&word.as_str()))
    }

    /// Ratings by the site for anime only make sense there.
    pub fn is_anime(&self) -> bool { [Some(&self.name), self.about.as_ref()].into_iter().flatten().any(|text| ListWords::plain(text).iter().any(|word| word == "anime")) }

    /// How many, and whose it is.
    pub fn facts(&self) -> Vec<String> {
        [self.size().map(|size| tr!("%lld titles", count = size)), self.owner.as_ref().map(|owner| tr!("By %@ on MDBList", owner))].into_iter().flatten().collect()
    }

    /// `None` for one that nobody else can see, or that nobody could open.
    fn of_entry(entry: &Value) -> Option<TitleList> {
        let entry = entry.as_object()?;
        let id = Loose::whole(entry.get("id")).filter(|id| *id > 0)?;
        let name = Loose::text(entry.get("name"))?;
        if entry.get("private").and_then(Value::as_bool) == Some(true) { return None }
        let text = |key: &str| Loose::text(entry.get(key)).map(str::to_owned);
        let count = |key: &str| Loose::count(entry.get(key));
        let mut posters = Loose::pictures(entry.get("poster"));
        posters.truncate(3);
        let mut list = TitleList {
            path: format!("lists/{id}"), name: name.to_owned(), owner: text("user_name"), about: text("description"), films: count("movies"),
            series: count("shows"), count: count("items"), likes: count("likes"), posters: (!posters.is_empty()).then_some(posters),
        };
        // One that has only films isn't always counted by kind.
        match text("mediatype").map(|kind| kind.to_lowercase()).as_deref() {
            Some("movie") => (list.films, list.series) = (list.films.or(list.count), Some(0)),
            Some("show") => (list.films, list.series) = (Some(0), list.series.or(list.count)),
            _ => {}
        }
        Some(list)
    }

    /// `None` when it isn't an answer with lists.
    pub fn read(answer: &[u8]) -> Option<Vec<TitleList>> {
        let entries: Vec<Value> = serde_json::from_slice(answer).ok()?;
        Some(entries.iter().filter_map(TitleList::of_entry).filter(|list| list.size() != Some(0)).collect())
    }

    pub fn read_one(answer: &[u8]) -> Option<TitleList> {
        let found: Value = serde_json::from_slice(answer).ok()?;
        TitleList::of_entry(found.as_array().and_then(|all| all.first()).unwrap_or(&found))
    }

    /// The ones whose name fits best first, and among those the ones that most people like. Of two that are the same, the one that more like.
    pub fn sorted(mut lists: Vec<TitleList>, words: &str) -> Vec<TitleList> {
        lists.sort_by_key(|list| Reverse(list.likes.unwrap_or(0)));
        let mut lists = TitleList::once(lists);
        lists.sort_by_cached_key(|list| Reverse(ListWords::fit(&list.name, words)));
        lists
    }

    /// Without those that came before under the same name and with as many titles.
    pub fn once(mut lists: Vec<TitleList>) -> Vec<TitleList> {
        let mut seen: FxHashSet<String> = FxHashSet::default();
        lists.retain(|list| seen.insert(list.path.clone()) && seen.insert(format!("{}\n{}", FilmName::plain(&list.name), list.size().unwrap_or(-1))));
        lists
    }
}

/// A film or series in a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedTitle {
    /// IMDb's number. Nothing here can open a title without one.
    pub id: String,
    pub r#type: String,
    pub name: String,
    pub year: Option<i64>,
    pub picture: Option<Url>,
    /// What it has from each site.
    pub ratings: FxHashMap<Rater, f64>,
    /// How many people or critics that comes from, where it is said.
    pub votes: FxHashMap<Rater, i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedPage {
    pub titles: Vec<ListedTitle>,
    /// Leads to the next ones. `None` at the end.
    pub next: Option<String>,
}

impl ListedTitle {
    pub fn poster(&self) -> Poster {
        Poster {
            id: self.id.clone(), r#type: self.r#type.clone(), name: self.name.clone(), poster: usual("poster", &self.id).or_else(|| self.picture.clone()),
            shape: PosterShape::Poster, release: self.year.map(|year| year.to_string()), ..Poster::default()
        }
    }

    pub fn of_entry(entry: &Value) -> Option<ListedTitle> {
        let entry = entry.as_object()?;
        let id = Loose::text(entry.get("imdb_id")).or_else(|| Loose::text(entry.get("ids").and_then(|ids| ids.get("imdb")))).filter(|id| Wikidata::is_title(id))?;
        let name = Loose::text(entry.get("title"))?;
        let r#type = match Loose::text(entry.get("mediatype")).map(str::to_lowercase).as_deref() {
            None | Some("movie") => "movie",
            Some("show") => "series",
            _ => return None,
        };
        let all = ListedTitle::ratings(entry.get("ratings"), entry.get("score"));
        Some(ListedTitle {
            id: id.to_owned(), r#type: r#type.to_owned(), name: name.to_owned(), year: Loose::whole(entry.get("release_year")).filter(|year| *year > 1800),
            picture: Loose::pictures(entry.get("poster")).into_iter().next(), ratings: all.iter().map(|(rater, (value, _))| (*rater, *value)).collect(),
            votes: all.iter().filter_map(|(rater, (_, votes))| Some((*rater, (*votes)?))).collect(),
        })
    }

    /// What it has from each site, and from how many.
    /// - `score`: all of them in one number.
    pub fn ratings(ratings: Option<&Value>, score: Option<&Value>) -> FxHashMap<Rater, (f64, Option<i64>)> {
        let mut all = FxHashMap::default();
        for rating in ratings.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
            let Some(source) = Loose::text(rating.get("source")).map(str::to_lowercase) else { continue };
            let rater = if source == "mdblist" { Some(Rater::Together) } else { Rater::ALL.iter().copied().find(|rater| rater.source() == source) };
            let Some(rater) = rater else { continue };
            if let Some(value) = Loose::number(rating.get("value")).filter(|value| *value > 0.0 && *value <= rater.top()) {
                all.insert(rater, (value, Loose::count(rating.get("votes"))));
            }
        }
        if let Some(score) = Loose::number(score).filter(|score| (1.0..=100.0).contains(score)) { all.entry(Rater::Together).or_insert((score, None)); }
        all
    }

    /// `None` when it isn't an answer with titles.
    pub fn read(answer: &[u8]) -> Option<ListedPage> {
        let found: Value = serde_json::from_slice(answer).ok()?;
        fn some(entries: Option<&Value>) -> impl Iterator<Item = ListedTitle> { entries.and_then(Value::as_array).into_iter().flatten().filter_map(ListedTitle::of_entry) }
        if found.is_array() { return Some(ListedPage { titles: some(Some(&found)).collect(), next: None }) }
        let (movies, shows) = (found.get("movies"), found.get("shows"));
        if ![movies, shows].into_iter().flatten().any(Value::is_array) { return None }
        let pages = found.get("pagination");
        let is_last = pages.and_then(|pages| pages.get("has_more")).and_then(Value::as_bool) == Some(false);
        let next = if is_last { None } else { Loose::text(pages.and_then(|pages| pages.get("next_cursor"))).or_else(|| Loose::text(found.get("next_cursor"))) };
        Some(ListedPage { titles: some(movies).chain(some(shows)).collect(), next: next.map(str::to_owned) })
    }
}

/// How the titles of a list are put into order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ListOrder {
    /// As whoever made it has them.
    #[default]
    Own,
    Rated(Rater),
    Newest,
    Longest,
    Name,
}

impl ListOrder {
    pub fn all(is_anime: bool) -> Vec<ListOrder> {
        let raters = [Rater::Imdb, Rater::Metacritic, Rater::Tomatoes, Rater::Audience, Rater::Letterboxd, Rater::Ebert];
        let mut all = vec![ListOrder::Own];
        all.extend(raters.into_iter().chain(is_anime.then_some(Rater::Anime)).map(ListOrder::Rated));
        all.extend([ListOrder::Newest, ListOrder::Longest, ListOrder::Name]);
        all
    }

    /// MDBList's word for it. There "asc" brings the highest, the newest and the longest first.
    pub fn sort(self) -> Option<&'static str> {
        match self {
            ListOrder::Own => None,
            ListOrder::Rated(rater) => rater.list_order(),
            ListOrder::Newest => Some("released"),
            ListOrder::Longest => Some("runtime"),
            ListOrder::Name => Some("title"),
        }
    }

    pub fn label(self) -> String {
        match self {
            ListOrder::Own => tr!("The list’s order"),
            ListOrder::Rated(rater) => rater.name().to_owned(),
            ListOrder::Newest => tr!("Newest first"),
            ListOrder::Longest => tr!("Longest first"),
            ListOrder::Name => tr!("By name"),
        }
    }

    /// What stands under a poster in this order.
    pub fn note(self, title: &ListedTitle) -> Option<String> {
        match self {
            ListOrder::Rated(rater) => title.ratings.get(&rater).map(|value| rater.text(*value)),
            ListOrder::Newest => title.year.map(|year| year.to_string()),
            ListOrder::Own | ListOrder::Longest | ListOrder::Name => None,
        }
    }
}
