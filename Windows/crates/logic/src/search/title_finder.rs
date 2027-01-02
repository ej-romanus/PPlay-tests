//! Finds films and series among those that PPlay knows by itself.

use super::{NameFit, NameMatch, SearchName, SearchNames, SearchWords};
use crate::core::{KeptTitle, Poster};
use crate::letterboxd::FilmYears;
use crate::people::Person;
use crate::taste::TasteTable;
use crate::title::AlikeTitle;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

/// What the titles on this device have for some words, before anyone is asked.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchFound {
    pub words: String,
    /// The ones that fit best, without the viewer's own.
    pub top: Vec<Poster>,
    pub yours: Vec<KeptTitle>,
    pub people: Vec<Person>,
    /// Someone among them is meant rather than a title.
    pub are_people_first: bool,
    /// None of the others fits better than one of the viewer's own.
    pub are_yours_first: bool,
    /// One of them is called exactly this.
    pub is_named: bool,
    /// What was meant, when nothing has these words: "Harry Potter".
    pub meant: Vec<String>,
    /// What to ask the add-ons for. They mostly know a title by its English name, and none of its episodes.
    pub asks: String,
}

impl Default for SearchFound {
    fn default() -> SearchFound {
        SearchFound {
            words: String::new(),
            top: Vec::new(),
            yours: Vec::new(),
            people: Vec::new(),
            are_people_first: false,
            are_yours_first: true,
            is_named: false,
            meant: Vec::new(),
            asks: String::new(),
        }
    }
}

impl SearchFound { pub fn is_empty(&self) -> bool { self.top.is_empty() && self.yours.is_empty() } }

/// How well a title fits what was typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleFit { pub score: f64, pub is_whole: bool }

struct Entry {
    poster: Poster,
    /// Its own first.
    name: SearchName,
    others: Option<Arc<[SearchName]>>,
    fame: f64,
    year: Option<i64>,
}

#[derive(Clone, Copy)]
struct Hit {
    place: usize,
    found: NameMatch,
    score: f64,
    /// By another name than its own.
    is_other: bool,
}

/// What it always knows. That takes the longest to read, so it stays.
pub struct Shelf {
    entries: Vec<Entry>,
    places: FxHashMap<String, usize>,
    /// Their names with their years, for titles that an add-on numbers in a way of its own.
    had: FxHashSet<String>,
    table: &'static TasteTable,
    names: Cow<'static, SearchNames>,
}

impl Clone for SearchNames { fn clone(&self) -> SearchNames { SearchNames { known: self.known.clone(), others: self.others.clone() } } }

impl Shelf {
    /// Reading it takes a moment the first time.
    pub fn shared() -> Arc<Shelf> {
        static SHARED: LazyLock<Arc<Shelf>> = LazyLock::new(|| Arc::new(Shelf::new(TasteTable::shared(), Cow::Borrowed(SearchNames::shared()))));
        SHARED.clone()
    }

    pub fn new(table: &'static TasteTable, names: Cow<'static, SearchNames>) -> Shelf {
        let posters: Vec<Poster> = table.titles.iter().map(AlikeTitle::as_poster).collect();
        let had = posters.iter().filter_map(Poster::name_and_year).collect();
        let places = posters.iter().enumerate().map(|(place, poster)| (poster.id.clone(), place)).collect();
        let entries = posters.into_iter().map(|poster| entry(poster, table, &names, None)).collect();
        Shelf { entries, places, had, table, names }
    }
}

fn entry(poster: Poster, table: &TasteTable, names: &SearchNames, place: Option<usize>) -> Entry {
    Entry {
        name: SearchName::new(&poster.name),
        others: names.others.get(&poster.id).cloned(),
        fame: fame(&poster.id, table, names, place).unwrap_or_default(),
        year: FilmYears::year(poster.release.as_deref()),
        poster,
    }
}

fn fame_at(place: usize) -> f64 { (2.2 - 0.03 * place as f64).max(0.4) }

/// From about -3 to 4. `None` for a title that nobody has said anything about.
fn fame(id: &str, table: &TasteTable, names: &SearchNames, place: Option<usize>) -> Option<f64> {
    let entry = table.known(id);
    let known = [entry.map(|entry| entry.fame), names.known.get(id).map(|known| -0.5 + 0.9 * *known as f64), place.map(fame_at)];
    let most = known.into_iter().flatten().max_by(f64::total_cmp)?;
    Some(most + (entry.map_or(60.0, |entry| entry.quality) - 60.0) / 30.0)
}

struct Kept { title: KeptTitle, name: SearchName, others: Option<Arc<[SearchName]>> }

/// Finds films and series among those that PPlay knows by itself: the good ones that it ships with, the popular ones that are on the device already,
/// and the viewer's own. It answers within a few milliseconds, also without a connection. Away from the window's thread.
pub struct TitleFinder {
    shelf: Arc<Shelf>,
    /// How far up they are in a list of popular titles.
    places: FxHashMap<String, usize>,
    /// How well known those on the shelf are, with what the lists say.
    fames: Vec<f64>,
    /// Those that come after the ones on the shelf.
    more: Vec<Entry>,
    kept: Vec<Kept>,
}

impl TitleFinder {
    pub const MOST: usize = 10;
    const MOST_KEPT: usize = 12;

    /// - `popular`: titles with their places in a list, the best known ones first.
    /// - `kept`: the viewer's own, the last one they did something with first.
    pub fn new(popular: Vec<(Poster, usize)>, kept: Vec<KeptTitle>) -> TitleFinder { TitleFinder::with(Shelf::shared(), popular, kept) }

    pub fn with(shelf: Arc<Shelf>, popular: Vec<(Poster, usize)>, kept: Vec<KeptTitle>) -> TitleFinder {
        let mut places: FxHashMap<String, usize> = FxHashMap::with_capacity_and_hasher(popular.len(), Default::default());
        for (poster, place) in &popular {
            match places.get_mut(poster.id.as_str()) {
                Some(first) => *first = (*first).min(*place),
                None => { places.insert(poster.id.clone(), *place); }
            }
        }
        let fames = shelf.entries.iter().map(|entry| places.get(&entry.poster.id).map_or(entry.fame, |first| entry.fame.max(fame_at(*first)))).collect();
        let (mut had, mut more) = (FxHashSet::default(), Vec::new());
        for (poster, _) in popular {
            if !["movie", "series"].contains(&poster.r#type.as_str()) || shelf.places.contains_key(&poster.id) || !had.insert(poster.id.clone()) { continue }
            if !poster.id.starts_with("tt") && poster.name_and_year().is_some_and(|name| shelf.had.contains(&name)) { continue }
            let place = places.get(&poster.id).copied();
            more.push(entry(poster, shelf.table, &shelf.names, place));
        }
        let kept = kept.into_iter().map(|title| Kept { name: SearchName::new(&title.name), others: shelf.names.others.get(&title.id).cloned(), title }).collect();
        TitleFinder { shelf, places, fames, more, kept }
    }

    fn entry(&self, place: usize) -> &Entry { self.shelf.entries.get(place).unwrap_or_else(|| &self.more[place - self.shelf.entries.len()]) }
    fn fame(&self, place: usize) -> f64 { self.fames.get(place).copied().unwrap_or_else(|| self.more[place - self.fames.len()].fame) }

    // Finding

    /// Titles whose names have these words. Only where there are none, those that have nearly the same.
    pub fn find(&self, text: &str) -> SearchFound {
        let words = SearchWords::new(text);
        let mut found = SearchFound { words: text.to_owned(), asks: text.to_owned(), ..SearchFound::default() };
        if words.name.is_empty() { return found }
        let ((mut hits, mut is_by_rest), mut mine) = (self.hits(&words, false), self.yours(&words, false));
        // Films with the same letters at the beginning of their words, that hardly anyone calls by those.
        hits.retain(|hit| !(hit.found.is_short && self.fame(hit.place) < 1.2));
        let is_corrected = hits.is_empty() && mine.is_empty() && words.name.is_enough();
        if is_corrected { ((hits, is_by_rest), mine) = (self.hits(&words, true), self.yours(&words, true)) }
        found.yours = mine.iter().map(|(title, _)| (*title).clone()).collect();
        let best = hits.iter().map(|hit| hit.score).max_by(f64::total_cmp).unwrap_or_default();
        let own: FxHashSet<&str> = mine.iter().map(|(title, _)| title.id.as_str()).collect();
        // What fits much worse than the first one wasn't meant.
        hits.retain(|hit| hit.score > best - 7.0);
        hits.sort_by(|one, other| other.score.total_cmp(&one.score).then(one.place.cmp(&other.place)));
        let poster = |hit: &Hit| &self.entry(hit.place).poster;
        let first = hits.iter().find(|hit| !own.contains(poster(hit).id.as_str()));
        if let Some((first, (_, mine))) = first.zip(mine.first()) { found.are_yours_first = mine.score >= first.found.score }
        let is_whole = |found: &NameMatch| found.fit == Some(NameFit::Whole);
        found.is_named = !is_corrected && (hits.iter().any(|hit| is_whole(&hit.found)) || mine.iter().any(|(_, found)| is_whole(found)));
        if is_corrected {
            let names = mine.iter().map(|(title, _)| title.name.as_str()).chain(hits.iter().filter(|hit| hit.found.score >= 0.6).map(|hit| poster(hit).name.as_str()));
            let (typed, mut seen) = (words.rest_text.as_deref().unwrap_or(text), FxHashSet::default());
            found.meant = names.take(TitleFinder::MOST).map(|name| SearchName::corrected_by(typed, name))
                .filter(|name| seen.insert(SearchName::new(name).plain().to_owned())).take(3).collect();
        } else if let Some(one) = hits.first().filter(|one| one.is_other && is_whole(&one.found) && hits[1..].iter().all(|hit| hit.found.fit == Some(NameFit::Words))) {
            // Only when nothing else begins like this: "star wars" means more than the first of them.
            found.asks = poster(one).name.clone();
        } else if let Some(rest) = words.rest_text.filter(|_| is_by_rest && !(hits.is_empty() && mine.is_empty())) {
            found.asks = rest;
        }
        found.top = hits.iter().map(poster).filter(|poster| !own.contains(poster.id.as_str())).take(TitleFinder::MOST).cloned().collect();
        found
    }

    /// How well a title from an add-on fits, on the same scale as those above, and `None` when its name doesn't have the words.
    /// - `place`: in the add-on's list. It names what most people look for first.
    pub fn score(&self, poster: &Poster, words: &SearchWords, place: usize) -> Option<TitleFit> {
        let (own, others) = (SearchName::new(&poster.name), self.shelf.names.others.get(&poster.id).map(|others| &**others));
        let whole = best(&own, others, &words.name, false);
        let rest = words.rest.as_ref().and_then(|rest| best(&own, others, rest, false));
        // Most of what an add-on finds doesn't have the words, so this comes after them.
        if whole.is_none() && rest.is_none() { return None }
        let fame = fame(&poster.id, self.shelf.table, &self.shelf.names, self.places.get(&poster.id).copied())
            .unwrap_or(if place < 3 { 0.5 - 0.3 * place as f64 } else { -1.5 });
        if let Some((found, _)) = whole.filter(|(found, _)| found.fit != Some(NameFit::Words) || rest.is_none()) {
            return Some(TitleFit { score: score(&found, fame), is_whole: found.fit == Some(NameFit::Whole) })
        }
        let (year, is_series) = (FilmYears::year(poster.release.as_deref()), poster.r#type != "movie");
        rest.map(|(found, _)| TitleFit { score: score(&found, fame) + extra(words, year, is_series), is_whole: found.fit == Some(NameFit::Whole) })
    }

    fn all(&self, typed: &SearchName, corrects: bool, extra: impl Fn(&Entry) -> f64) -> Vec<Hit> {
        self.shelf.entries.iter().chain(&self.more).enumerate().filter_map(|(place, entry)| {
            let (found, is_other) = best(&entry.name, entry.others.as_deref(), typed, corrects)?;
            Some(Hit { place, found, score: score(&found, self.fame(place)) + extra(entry), is_other })
        }).collect()
    }

    /// Gives also back whether the year or the episode was taken off for them.
    fn hits(&self, words: &SearchWords, corrects: bool) -> (Vec<Hit>, bool) {
        let mut whole = self.all(&words.name, corrects, |_| 0.0);
        if !words.name.is_enough() { whole.retain(|hit| hit.found.fit == Some(NameFit::Whole)) }
        // "Wonder Woman 1984" is a name with its year, and "dune 2021" isn't.
        let is_near = |found: &NameMatch| matches!(found.fit, Some(NameFit::Whole | NameFit::Beginning));
        let Some(rest) = words.rest.as_ref().filter(|_| !whole.iter().any(|hit| is_near(&hit.found))) else { return (whole, false) };
        let mut best: FxHashMap<usize, Hit> = whole.into_iter().map(|hit| (hit.place, hit)).collect();
        for mut hit in self.all(rest, corrects, |entry| extra(words, entry.year, entry.poster.r#type != "movie")) {
            if hit.score <= best.get(&hit.place).map_or(-100.0, |known| known.score) { continue }
            if words.year.zip(self.entry(hit.place).year).is_some_and(|(year, other)| (year - other).abs() > 1) {
                // A word of its name and another year are too little, and with the whole name it is another film.
                if !is_near(&hit.found) { continue }
                hit.found.fit = Some(NameFit::Beginning);
            }
            best.insert(hit.place, hit);
        }
        let mut best: Vec<Hit> = best.into_values().collect();
        best.sort_by_key(|hit| hit.place);
        (best, true)
    }

    /// Among those that fit as well, the last one they did something with comes first.
    fn yours(&self, words: &SearchWords, corrects: bool) -> Vec<(&KeptTitle, NameMatch)> {
        if !words.name.is_enough() { return Vec::new() }
        let mut found: Vec<(&KeptTitle, NameMatch)> = self.kept.iter().filter_map(|one| {
            let others = one.others.as_deref();
            let (mut found, _) = best(&one.name, others, &words.name, corrects).or_else(|| best(&one.name, others, words.rest.as_ref()?, corrects))?;
            // Of theirs nobody knows how many call it by its first letters.
            if found.is_short { found.score = 0.9 }
            Some((&one.title, found))
        }).collect();
        found.sort_by(|one, other| other.1.score.total_cmp(&one.1.score));
        found.truncate(TitleFinder::MOST_KEPT);
        found
    }
}

fn score(found: &NameMatch, fame: f64) -> f64 { 10.0 * found.score + 0.55 * fame }

/// What the year and the episode say.
fn extra(words: &SearchWords, year: Option<i64>, is_series: bool) -> f64 {
    let years = words.year.zip(year).map_or(0.0, |(wanted, year)| match (year - wanted).abs() { 0 => 3.0, 1 => 2.0, _ => -3.0 });
    years + if !words.is_episode { 0.0 } else if is_series { 2.0 } else { -2.0 }
}

/// Gives also back whether it is another name than its own.
fn best(own: &SearchName, others: Option<&[SearchName]>, typed: &SearchName, corrects: bool) -> Option<(NameMatch, bool)> {
    let mut best = own.matching(typed, corrects).filter(|found| found.score > 0.0).map(|found| (found, false));
    for name in others.into_iter().flatten() {
        // Another name says nothing by a word of it alone.
        let Some(found) = name.matching(typed, corrects).filter(|found| found.fit != Some(NameFit::Words) || found.is_short) else { continue };
        if found.score > best.map_or(0.0, |(best, _)| best.score) { best = Some((found, true)) }
    }
    best
}
