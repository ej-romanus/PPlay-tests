//! What the page of results shows.

use super::{SearchFound, SearchName, TitleFit};
use crate::core::{BoardRow, KeptTitle, LoadState, Poster, Search, TypeName};
use crate::letterboxd::FilmYears;
use pplay_base::tr;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct SearchGroup { pub r#type: String, pub items: Vec<Poster> }

impl SearchGroup {
    pub fn name(&self) -> String { TypeName::of(&self.r#type) }

    /// `None` when nothing is left.
    fn filtered(&self, stays: impl Fn(&Poster) -> bool) -> Option<SearchGroup> {
        let items: Vec<Poster> = self.items.iter().filter(|poster| stays(poster)).cloned().collect();
        (!items.is_empty()).then(|| SearchGroup { r#type: self.r#type.clone(), items })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchLack { NothingFound, Failed }

/// The last that the add-ons found, and for which words. It stays while they look for the next ones.
#[derive(Clone, Debug, PartialEq)]
struct Answer { words: String, groups: Vec<SearchGroup> }

/// What the page of results shows: the titles that fit best, and below them one row of films and one of series, whichever add-on found them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchShown {
    /// What this belongs to.
    pub words: String,
    pub top: Vec<Poster>,
    /// What isn't among those above already, nor among the viewer's own.
    pub groups: Vec<SearchGroup>,
    /// Nothing is there yet, and nothing from before could stand in for it.
    pub is_waiting: bool,
    /// The rows are from the words before.
    pub is_held: bool,
    /// Everyone has answered, or had long enough to.
    pub is_done: bool,
    /// Why there is nothing, once that is certain.
    pub lack: Option<SearchLack>,
    /// An add-on didn't answer.
    pub has_failed: bool,
    /// One is still being asked although this is done.
    pub is_still_asking: bool,
    /// An add-on has a title that is called exactly this.
    pub is_named: bool,
    /// Or one that has these words in its name.
    pub has_name: bool,
    /// All of them have answered, and none has anything.
    pub has_nothing: bool,
    answer: Option<Answer>,
}

impl SearchShown {
    pub const MOST_ON_TOP: usize = 10;
    const MOST_IN_A_ROW: usize = 60;
    /// With no more than this a row for each kind would stand nearly empty.
    const FEW: usize = 6;

    /// What comes after this. Nothing that is there already moves for what arrives later: the rows change over once, at the first answer.
    /// - `held`: what is shown now.
    /// - `search`: the add-ons' answers for these words. `None` while they weren't asked.
    /// - `found`: what the titles on this device have.
    /// - `is_late`: whoever hasn't answered by now isn't waited for.
    /// - `score`: how well a title fits what was typed, with its place in its list.
    pub fn next(
        held: Option<&SearchShown>, search: Option<&Search>, found: &SearchFound, is_late: bool, score: &dyn Fn(&Poster, usize) -> Option<TitleFit>,
    ) -> SearchShown {
        let rows = search.map_or(&[][..], |search| &search.rows);
        let asked = rows.iter().any(|row| matches!(row.state, LoadState::Loading | LoadState::Waiting));
        let mut all = Titles::of(rows);
        let hits = all.fitting(score);
        all.sort_by(&hits);
        let is_done = search.is_some() && (is_late || !asked);
        let mut next = SearchShown {
            words: found.words.clone(),
            top: found.top.clone(),
            is_done,
            is_still_asking: is_done && asked,
            has_failed: rows.iter().any(|row| row.state == LoadState::Failed),
            has_name: !hits.is_empty(),
            is_named: hits.iter().any(|hit| hit.fit.is_whole),
            ..SearchShown::default()
        };
        let before = held.and_then(|held| held.answer.as_ref());

        if all.groups.is_empty() {
            next.has_nothing = search.is_some_and(|search| search.state == LoadState::Empty) && !next.has_failed;
            if !next.is_done {
                if let Some(answer) = before.filter(|answer| SearchName::new(&answer.words).goes_on(&SearchName::new(&found.words))) {
                    let fitting: Vec<SearchGroup> = answer.groups.iter().filter_map(|group| group.filtered(|poster| score(poster, 0).is_some())).collect();
                    let old = Titles { groups: if fitting.is_empty() { answer.groups.clone() } else { fitting } };
                    let hits = old.fitting(score);
                    next.begin(&old, &hits, found, score);
                    next.is_held = !next.groups.is_empty() || next.top != found.top;
                }
                next.is_waiting = !next.is_held;
            } else if search.is_some_and(|search| search.state == LoadState::Failed) {
                next.lack = Some(SearchLack::Failed);
            } else if next.top.is_empty() {
                next.lack = Some(SearchLack::NothingFound);
            }
            next.answer = before.cloned();
            return next
        }
        if let Some(held) = held.filter(|held| !held.is_held && before.is_some_and(|answer| answer.words == found.words)) {
            (next.top, next.groups) = (held.top.clone(), held.groups.clone());
            next.add(&all, &hits, &found.yours);
        } else {
            next.begin(&all, &hits, found, score);
        }
        next.answer = Some(Answer { words: found.words.clone(), groups: all.groups });
        next
    }

    /// The first answer.
    fn begin(&mut self, all: &Titles, hits: &[Hit], found: &SearchFound, score: &dyn Fn(&Poster, usize) -> Option<TitleFit>) {
        let yours: Vec<Poster> = found.yours.iter().map(Poster::from).collect();
        let known = Seen::new(found.top.iter().chain(&yours));
        let top: Vec<Poster> = {
            // One that is called exactly this and is better known may stand before those that the device found.
            let first = found.top.first().and_then(|poster| score(poster, 0)).map_or(-100.0, |fit| fit.score);
            let (before, after): (Vec<&Hit>, Vec<&Hit>) = hits.iter().filter(|hit| !known.has(&hit.poster))
                .partition(|hit| found.top.is_empty() || first < 0.0 || hit.fit.is_whole && hit.fit.score > first);
            before.iter().map(|hit| &hit.poster).chain(&found.top).chain(after.iter().map(|hit| &hit.poster)).take(SearchShown::MOST_ON_TOP).cloned().collect()
        };
        self.top = top;
        let above = Seen::new(self.top.iter().chain(&yours));
        let mut groups: Vec<SearchGroup> = all.groups.iter().filter_map(|group| group.filtered(|poster| !above.has(poster))).collect();
        for group in &mut groups { group.items.truncate(SearchShown::MOST_IN_A_ROW) }
        let rest: usize = groups.iter().map(|group| group.items.len()).sum();
        // So little that all of it has room in one row. Only at once, or it would jump away under a finger.
        if self.is_done && !self.is_still_asking && self.top.len() + rest <= SearchShown::FEW && (!self.top.is_empty() && rest > 0 || groups.len() > 1) {
            self.top.extend(groups.drain(..).flat_map(|group| group.items));
        }
        self.groups = groups;
    }

    /// What came later goes to the end.
    fn add(&mut self, all: &Titles, hits: &[Hit], yours: &[KeptTitle]) {
        let yours: Vec<Poster> = yours.iter().map(Poster::from).collect();
        let (new, more) = {
            let known = Seen::new(self.top.iter().chain(self.groups.iter().flat_map(|group| &group.items)).chain(&yours));
            let room = SearchShown::MOST_ON_TOP.saturating_sub(self.top.len());
            let new: Vec<Poster> = hits.iter().map(|hit| &hit.poster).filter(|poster| !known.has(poster)).take(room).cloned().collect();
            let above = Seen::new(&new);
            let more: Vec<SearchGroup> = all.groups.iter().filter_map(|group| group.filtered(|poster| !known.has(poster) && !above.has(poster))).collect();
            (new, more)
        };
        self.top.extend(new);
        for group in more {
            if let Some(known) = self.groups.iter_mut().find(|known| known.r#type == group.r#type) {
                known.items.extend(group.items);
                known.items.truncate(SearchShown::MOST_IN_A_ROW);
            } else { self.groups.push(group) }
        }
    }

    /// Everything in one list.
    pub fn lines(&self) -> impl Iterator<Item = &Poster> { self.top.iter().chain(self.groups.iter().flat_map(|group| &group.items)) }

    /// For the screen reader.
    pub fn spoken(&self) -> String {
        let count = self.lines().count();
        if count == 0 { tr!("Nothing found") } else { tr!("%lld results", count = count) }
    }
}

struct Hit {
    poster: Poster,
    fit: TitleFit,
    /// Where it stood.
    place: usize,
    group: usize,
}

/// A title is the same when it has the same number, or the same name and year. Add-ons number them in ways of their own.
struct Seen<'a> { ids: FxHashSet<(&'a str, &'a str)>, names: FxHashSet<String> }

impl<'a> Seen<'a> {
    fn new(posters: impl IntoIterator<Item = &'a Poster>) -> Seen<'a> {
        let mut seen = Seen { ids: FxHashSet::default(), names: FxHashSet::default() };
        for poster in posters {
            seen.ids.insert(ids(poster));
            seen.names.extend(poster.name_and_year());
        }
        seen
    }

    fn has(&self, poster: &Poster) -> bool {
        self.ids.contains(&ids(poster)) || !self.names.is_empty() && poster.name_and_year().is_some_and(|name| self.names.contains(&name))
    }
}

/// Two types can use the same id.
fn ids(poster: &Poster) -> (&str, &str) { (&poster.r#type, &poster.id) }

/// The titles that several add-ons have found, each once.
struct Titles { groups: Vec<SearchGroup> }

impl Titles {
    fn of(rows: &[BoardRow]) -> Titles {
        // By kind, and there by add-on, because one can have a title in more than one of its lists.
        let mut kinds: Vec<(&str, Vec<(&str, Vec<&Poster>)>)> = vec![("movie", Vec::new()), ("series", Vec::new())];
        for row in rows {
            for poster in row.items.iter() {
                let kind = if row.r#type != "anime" { row.r#type.as_str() } else if poster.r#type == "movie" { "movie" } else { "series" };
                let at = kinds.iter().position(|(known, _)| *known == kind).unwrap_or_else(|| { kinds.push((kind, Vec::new())); kinds.len() - 1 });
                let lists = &mut kinds[at].1;
                match lists.iter_mut().find(|(addon, _)| *addon == row.addon) {
                    Some((_, items)) => items.push(poster),
                    None => lists.push((&row.addon, vec![poster])),
                }
            }
        }
        kinds.retain(|(_, lists)| !lists.is_empty());
        Titles { groups: kinds.into_iter().map(|(kind, lists)| SearchGroup { r#type: kind.to_owned(), items: once(&by_turns(&lists)) }).collect() }
    }

    /// Those whose names have the words, the best first.
    fn fitting(&self, score: &dyn Fn(&Poster, usize) -> Option<TitleFit>) -> Vec<Hit> {
        let mut hits: Vec<Hit> = self.groups.iter().enumerate().flat_map(|(group, titles)| {
            titles.items.iter().enumerate().filter_map(move |(place, poster)| score(poster, place).map(|fit| Hit { poster: poster.clone(), fit, place, group }))
        }).collect();
        hits.sort_by(|one, other| other.fit.score.total_cmp(&one.fit.score).then((one.place, one.group).cmp(&(other.place, other.group))));
        hits
    }

    /// What fits comes first in the rows too, and the rest stays as the add-ons have it, as with an actor's films.
    fn sort_by(&mut self, hits: &[Hit]) {
        for (number, group) in self.groups.iter_mut().enumerate() {
            let places: FxHashMap<usize, usize> = hits.iter().filter(|hit| hit.group == number).enumerate().map(|(order, hit)| (hit.place, order)).collect();
            if places.is_empty() { continue }
            let mut items: Vec<(usize, Poster)> = std::mem::take(&mut group.items).into_iter().enumerate()
                .map(|(place, poster)| (places.get(&place).copied().unwrap_or(usize::MAX), poster)).collect();
            items.sort_by_key(|(order, _)| *order);
            group.items = items.into_iter().map(|(_, poster)| poster).collect();
        }
    }
}

/// The first of each, the second of each, and so on.
fn by_turns<'a>(lists: &[(&str, Vec<&'a Poster>)]) -> Vec<&'a Poster> {
    let most = lists.iter().map(|(_, items)| items.len()).max().unwrap_or_default();
    (0..most).flat_map(|place| lists.iter().filter_map(move |(_, items)| items.get(place).copied())).collect()
}

/// Of several copies the one with IMDb's number stays, because the most add-ons know that one, and then the one that anime have.
fn once(posters: &[&Poster]) -> Vec<Poster> {
    let (mut once, mut places, mut names): (Vec<&Poster>, FxHashMap<(&str, &str), usize>, FxHashMap<String, usize>) = Default::default();
    let worth = |poster: &Poster| if poster.id.starts_with("tt") { 2 } else if poster.id.starts_with("kitsu:") { 1 } else { 0 };
    for poster in posters.iter().copied() {
        let name = poster.name_and_year();
        if let Some(place) = places.get(&ids(poster)).or_else(|| names.get(name.as_ref()?)).copied() {
            if worth(poster) > worth(once[place]) { once[place] = poster }
            places.insert(ids(poster), place);
        } else {
            places.insert(ids(poster), once.len());
            if let Some(name) = name { names.insert(name, once.len()); }
            once.push(poster);
        }
    }
    once.into_iter().cloned().collect()
}

impl Poster {
    /// Without those that came before. Add-ons name some titles twice.
    pub fn unique(posters: &[Poster]) -> Vec<Poster> {
        let mut seen = FxHashSet::default();
        posters.iter().filter(|poster| seen.insert(ids(poster))).cloned().collect()
    }

    /// Two types can use the same id.
    pub fn key(&self) -> String { format!("{}\n{}", self.r#type, self.id) }

    /// The same for one title however add-ons number it. `None` without a year: two that share a name stay apart then.
    pub fn name_and_year(&self) -> Option<String> {
        FilmYears::year(self.release.as_deref()).map(|year| format!("{}\n{}\n{year}", self.r#type, SearchName::new(&self.name).plain()))
    }

    /// "Film, 2021" or "Series, 2008–2013".
    pub fn kind_and_years(&self) -> String {
        let kind = match self.r#type.to_lowercase().as_str() {
            "movie" => tr!("Film"),
            "channel" => tr!("Channel"),
            _ => TypeName::of(&self.r#type),
        };
        [Some(kind.as_str()), self.release.as_deref()].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
    }
}
