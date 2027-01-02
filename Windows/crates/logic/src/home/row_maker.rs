//! Makes Home's own rows, a few at a time and for as long as someone scrolls.

use super::home_idea::{Dice, HomeIdea, HomePlan, Order, PlanFor, Way};
use crate::core::Poster;
use crate::letterboxd::SeenTitles;
use crate::platform::Later;
use crate::taste::{Lately, PicksRest, Scored, TasteOrder, TasteStart, TasteTable};
use crate::title::{AlikeLibrary, AlikeOrder, AlikeTitle, PopularLists};
use pplay_base::{blocking, exec, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// One of Home's own rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MadeRow {
    pub id: String,
    pub name: String,
    pub items: Arc<Vec<Poster>>,
    /// Shown with their wide artwork. All of them have it.
    pub is_wide: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RowAnswer {
    pub rows: Vec<MadeRow>,
    /// The lists don't answer, so it is worth another try later.
    pub has_failed: bool,
    pub is_over: bool,
}

/// What the rows are made for, and from what.
pub struct RowsFor {
    pub only: Option<&'static str>,
    pub watching: Vec<AlikeTitle>,
    pub loved: Vec<AlikeTitle>,
    pub liked: Vec<AlikeTitle>,
    /// The ids of what waits in the library, if Home shows that.
    pub waiting: FxHashSet<String>,
    /// As "2026-12-26".
    pub day: String,
    /// How often the viewer asked for other rows today.
    pub turn: usize,
    pub lists: PopularLists,
    pub alike: AlikeLibrary,
    /// What was at the top for days already.
    pub rest: PicksRest,
    pub start: &'static TasteStart,
    pub taste: Rc<dyn Fn() -> Later<Arc<TasteOrder>>>,
    /// What the viewer has watched to its end.
    pub finished: Rc<dyn Fn() -> Later<Lately>>,
    /// What is watched most this week, films and series each in their order.
    pub chart: Rc<dyn Fn() -> Later<Vec<AlikeTitle>>>,
    /// The ids of what Home shows as most popular already.
    pub above: Rc<dyn Fn() -> Later<FxHashSet<String>>>,
}

impl RowsFor {
    /// For someone of whom nothing is known.
    pub fn day(day: &str, lists: PopularLists, alike: AlikeLibrary) -> RowsFor {
        RowsFor {
            only: None, watching: Vec::new(), loved: Vec::new(), liked: Vec::new(), waiting: FxHashSet::default(), day: day.into(), turn: 0, lists, alike,
            rest: PicksRest::default(), start: TasteStart::shared(),
            taste: Rc::new(|| Box::pin(async { Arc::new(TasteOrder::of_nobody(TasteTable::shared())) })),
            finished: Rc::new(|| Box::pin(async { Lately::default() })), chart: Rc::new(|| Box::pin(async { Vec::new() })),
            above: Rc::new(|| Box::pin(async { FxHashSet::default() })),
        }
    }
}

/// With fewer it isn't worth a row.
const FEWEST: usize = 8;
const MOST: usize = 24;
/// So many rows of posters are at least between two rows of wide artwork, and so many titles it takes.
const BETWEEN: usize = 3;
const FEWEST_WIDE: usize = 6;
/// So many titles later, one may come again.
const MEMORY: usize = 300;
/// A row of a genre whose titles are worth less than this in the middle isn't worth looking at.
const LEAST_QUALITY: f64 = 54.0;
/// So many in a row about one title may have stood in another just before. For what the viewer loved a moment ago it can be more, as
/// that row answers them, and nobody is in enough titles for it to matter.
const AGAIN: usize = 4;
const MORE_AGAIN: usize = 8;
/// The picks wait so long for the lists, and so long for what is closest to the titles below them.
const PATIENCE: Duration = Duration::from_millis(1500);
const PATIENCE_FOR_LIKES: Duration = Duration::from_millis(800);
/// What Top picks leaves for the row about a title: every second one of the closest, so that both have good ones.
const PLACES: [usize; 5] = [1, 3, 5, 7, 9];
/// Shorter ones are no film for an evening, in minutes.
const SHORTEST: i64 = 40;
/// They are named as writers of every film about the heroes they drew.
const DREW: [&str; 10] = [
    "Stan Lee", "Jack Kirby", "Bob Kane", "Bill Finger", "Jerry Siegel", "Joe Shuster", "Steve Ditko", "Don Heck", "Larry Lieber", "Joe Simon",
];

/// Makes Home's own rows, a few at a time and for as long as someone scrolls. It belongs to the window's thread and asks for things there.
/// What takes time it does at its desk, elsewhere.
pub struct RowMaker {
    desk: Arc<Mutex<Desk>>,
    lists: PopularLists,
    alike: AlikeLibrary,
    find_taste: Rc<dyn Fn() -> Later<Arc<TasteOrder>>>,
    find_finished: Rc<dyn Fn() -> Later<Lately>>,
    chart: Rc<dyn Fn() -> Later<Vec<AlikeTitle>>>,
    find_above: Rc<dyn Fn() -> Later<FxHashSet<String>>>,
    /// The viewer's taste is known, and with it the plan.
    has_plan: Cell<bool>,
    has_table: Cell<bool>,
}

impl RowMaker {
    pub const PICKS: &'static str = "picks";

    pub fn new(of: RowsFor) -> RowMaker {
        let seed = if of.turn == 0 { of.day.clone() } else { format!("{}/{}", of.day, of.turn) };
        let used = of.watching.iter().chain(&of.loved).chain(&of.liked).map(|title| title.id.clone()).collect();
        let desk = Desk {
            only: of.only, day: of.day, seed, rest: of.rest, start: of.start, watching: of.watching, loved: of.loved, liked: of.liked, waiting: of.waiting,
            finished: Lately::default(), taste: Arc::new(TasteOrder::of_nobody(TasteTable::none())), plan: VecDeque::new(), round: 0, made: 0,
            upright: BETWEEN - 1,
            names: FxHashSet::default(), recent: VecDeque::new(), used, shared: FxHashSet::default(), dropped: FxHashSet::default(),
            reserved: FxHashMap::default(),
        };
        RowMaker {
            desk: Arc::new(Mutex::new(desk)), lists: of.lists, alike: of.alike, find_taste: of.taste, find_finished: of.finished, chart: of.chart,
            find_above: of.above,
            has_plan: Cell::new(false), has_table: Cell::new(false),
        }
    }

    /// Anything at the desk, which never holds up the window.
    fn work<R: Send + 'static, W: FnOnce(&mut Desk) -> R + Send + 'static>(&self, work: W) -> impl Future<Output = R> + use<R, W> {
        let desk = self.desk.clone();
        blocking(move || work(&mut desk.lock().unwrap_or_else(PoisonError::into_inner)))
    }

    /// These stay on the page, and it goes on below them. Before the first `next`.
    pub fn go_on(&self, after: &[MadeRow]) {
        let mut desk = self.desk.lock().unwrap_or_else(PoisonError::into_inner);
        desk.dropped.extend(after.iter().map(|row| row.id.clone()));
        desk.names.extend(after.iter().map(|row| row.name.clone()));
        desk.recent.clear();
        for row in after { desk.remember(&row.items) }
        desk.upright = after.iter().rev().take_while(|row| !row.is_wide).count();
        desk.made = after.len();
    }

    /// - `seen`: what the viewer has watched or begun. None of that is recommended.
    pub async fn next(&self, count: usize, seen: &SeenTitles) -> RowAnswer {
        let (mut answer, mut failures) = (RowAnswer::default(), 0);
        if !self.has_plan.get() {
            let taste = (self.find_taste)().await;
            let finished = (self.find_finished)().await;
            self.has_table.set(!taste.table.titles.is_empty());
            self.work(|desk| desk.start_with(taste, finished)).await;
            self.has_plan.set(true);
            self.reserve(seen).await;
        }
        while answer.rows.len() < count {
            let Some(idea) = self.work(Desk::coming).await else {
                answer.is_over = true;
                break;
            };
            let Some(row) = self.make(&idea, seen).await else {
                failures += 1;
                let is_enough = failures >= 3;
                // It stays next in line behind the others.
                self.work(move |desk| if is_enough { desk.plan.push_front(idea) } else { desk.plan.push_back(idea) }).await;
                if is_enough {
                    answer.has_failed = true;
                    break;
                }
                continue;
            };
            failures = 0;
            answer.rows.extend(self.work(move |desk| desk.finish(row)).await);
        }
        answer
    }

    /// One more, for what the viewer said a moment ago that they love. `None` when too little is like it, or nothing answers.
    pub async fn row_for_loved(&self, title: &AlikeTitle, seen: &SeenTitles) -> Option<MadeRow> {
        let found = self.alike.titles(title, &[]).await;
        let (idea, watched, id, seen) = (HomeIdea::loved(title), HomeIdea::watched(title).id, title.id.clone(), seen.clone());
        self.work(move |desk| {
            let items = desk.pick(found, &seen, Some(&id), Picking { new: 0, again: MORE_AGAIN, keeps_waiting: true, ..Picking::default() });
            if items.is_empty() { return None }
            desk.used.insert(id);
            desk.names.insert(idea.name.clone());
            desk.dropped.extend([idea.id.clone(), watched]);
            desk.remember(&items);
            Some(MadeRow { id: idea.id, name: idea.name, items: Arc::new(items), is_wide: false })
        }).await
    }

    /// The first two rows about a title come right below Top picks, which would take the closest ones from them.
    async fn reserve(&self, seen: &SeenTitles) {
        let titles: Vec<(String, AlikeTitle)> = self.work(|desk| {
            if desk.dropped.contains(RowMaker::PICKS) { return Vec::new() }
            desk.plan.iter().take(12).filter(|idea| !desk.dropped.contains(&idea.id)).filter_map(|idea| {
                if let Way::Like(title) = &idea.way { Some((idea.id.clone(), AlikeTitle::clone(title))) } else { None }
            }).take(2).collect()
        }).await;
        if titles.is_empty() { return }
        let found = exec::all(titles.iter().map(|(_, title)| exec::within(PATIENCE_FOR_LIKES, self.alike.titles(title, &[])))).await;
        let (seen, ids) = (seen.clone(), titles.into_iter().map(|one| one.0));
        let found: Vec<(String, Vec<Poster>)> = ids.zip(found.into_iter().map(Option::unwrap_or_default)).collect();
        self.work(move |desk| for (id, found) in found {
            let new = desk.suggested_posters(&found, &seen, None);
            let places = PLACES.iter().filter_map(|place| new.get(*place)).map(|poster| poster.id.clone()).collect();
            desk.reserved.insert(id, places);
        }).await
    }

    /// `None` when its lists don't answer. Without items when there is too little for it.
    async fn make(&self, idea: &HomeIdea, seen: &SeenTitles) -> Option<MadeRow> {
        let row = |name: String, items: Vec<Poster>| Some(MadeRow { id: idea.id.clone(), name, items: Arc::new(items), is_wide: false });
        let mut above = FxHashSet::default();
        let own = seen.clone();
        match &idea.way {
            Way::Like(title) => {
                let (found, id) = (self.alike.titles(title, &[]).await, title.id.clone());
                return row(idea.name.clone(), self.work(move |desk| desk.pick(found, &own, Some(&id), Picking::default())).await);
            }
            Way::Mood(mood) => {
                let key = mood.key;
                return row(idea.name.clone(), self.work(move |desk| desk.mood(key, &own)).await);
            }
            Way::Chart => {
                above = (self.find_above)().await;
                let (chart, shown) = ((self.chart)().await, above.clone());
                let items = self.work(move |desk| desk.chart(&chart, &shown, &own)).await;
                if !items.is_empty() { return row(idea.name.clone(), items) }
            }
            _ => {}
        }
        let goes_without = idea.way == Way::Picks && self.has_table.get();
        let asked = self.lists.titles(&idea.pages);
        let listed = if goes_without { exec::within(PATIENCE, asked).await.flatten() } else { asked.await };
        // The picks go without the lists if they must.
        let all = if goes_without { listed.unwrap_or_default() } else { listed? };
        let own = seen.clone();
        match idea.way {
            Way::Like(_) | Way::Mood(_) => None,
            Way::LikeSeen(_) => {
                let Some(title) = self.work(move |desk| desk.seen_one(&all, &own)).await else { return row(idea.name.clone(), Vec::new()) };
                let (found, own) = (self.alike.titles(&title, &[]).await, seen.clone());
                row(tr!("Because you watched %@", title.name), self.work(move |desk| desk.pick(found, &own, None, Picking::default())).await)
            }
            Way::Person(_) => {
                let (name, items) = self.work(move |desk| desk.person(&all, &own)).await?;
                row(name, items)
            }
            Way::Picks => {
                let (name, items) = self.work(move |desk| desk.picks(&all, &own)).await;
                row(name, items)
            }
            Way::Fitting | Way::Chart => {
                let own_idea = idea.clone();
                row(idea.name.clone(), self.work(move |desk| desk.fitting(&own_idea, &all, &above, &own)).await)
            }
        }
    }
}

/// How `pick` picks.
#[derive(Clone, Copy)]
struct Picking {
    /// With fewer there is no row.
    fewest: usize,
    /// So many of them have to be new.
    new: usize,
    again: usize,
    keeps_waiting: bool,
}

impl Default for Picking { fn default() -> Picking { Picking { fewest: FEWEST, new: FEWEST, again: AGAIN, keeps_waiting: false } } }

/// What the maker knows, and what it works out from that. Off the window's thread.
struct Desk {
    only: Option<&'static str>,
    day: String,
    seed: String,
    rest: PicksRest,
    start: &'static TasteStart,
    watching: Vec<AlikeTitle>,
    loved: Vec<AlikeTitle>,
    liked: Vec<AlikeTitle>,
    /// Has a row of its own already.
    waiting: FxHashSet<String>,
    finished: Lately,
    taste: Arc<TasteOrder>,
    /// Without the one that is being made.
    plan: VecDeque<HomeIdea>,
    round: usize,
    /// The rows since this round began.
    made: usize,
    /// The rows of posters since the last one with wide artwork. The second row is the first that can be one.
    upright: usize,
    names: FxHashSet<String>,
    recent: VecDeque<String>,
    /// What a row already was about.
    used: FxHashSet<String>,
    /// What stood in the rows about people. All of a series of films has the same few.
    shared: FxHashSet<String>,
    /// What the plan has to leave out now.
    dropped: FxHashSet<String>,
    /// What belongs to rows that are still to come, by the row's id.
    reserved: FxHashMap<String, FxHashSet<String>>,
}

impl Desk {
    fn start_with(&mut self, taste: Arc<TasteOrder>, finished: Lately) {
        (self.taste, self.finished) = (taste, finished);
        self.used.extend(self.finished.titles.iter().map(|title| title.id.clone()));
        self.plan = HomePlan::ideas(PlanFor {
            only: self.only, watching: &self.watching, loved: &self.loved, liked: &self.liked, finished: &self.finished, taste: &self.taste, day: &self.day,
            seed: &self.seed,
        }).into();
    }

    /// The next one to make. `None` after a whole round without a row: the lists have no more.
    fn coming(&mut self) -> Option<HomeIdea> {
        loop {
            let Some(idea) = self.plan.pop_front() else {
                if self.round > 0 && self.made == 0 { return None }
                self.plan = HomePlan::further(self.round, self.only).into();
                (self.round, self.made) = (self.round + 1, 0);
                continue;
            };
            if !self.dropped.contains(&idea.id) { return Some(idea) }
            self.reserved.remove(&idea.id);
        }
    }

    /// `None` for one that isn't shown.
    fn finish(&mut self, mut row: MadeRow) -> Option<MadeRow> {
        self.reserved.remove(&row.id);
        // From the second round on each genre's name comes again, far below the last time.
        if row.items.is_empty() || self.dropped.contains(&row.id) || !(self.names.insert(row.name.clone()) || self.round > 1) { return None }
        self.widen(&mut row);
        self.made += 1;
        self.remember(&row.items);
        Some(row)
    }

    fn remember(&mut self, items: &[Poster]) {
        self.recent.extend(items.iter().map(|item| item.id.clone()));
        let more = self.recent.len().saturating_sub(MEMORY);
        self.recent.drain(..more);
    }

    /// Now and then a row has large pictures, so that the page doesn't look the same all the way down.
    fn widen(&mut self, row: &mut MadeRow) {
        let wide = row.items.iter().filter(|item| item.background.is_some()).count();
        if self.upright < BETWEEN || wide < FEWEST_WIDE || wide * 3 < row.items.len() * 2 { return self.upright += 1 }
        if wide < row.items.len() { Arc::make_mut(&mut row.items).retain(|item| item.background.is_some()) }
        (row.is_wide, self.upright) = (true, 0);
    }

    fn has_table(&self) -> bool { !self.taste.table.titles.is_empty() }
    fn is_wanted(&self, r#type: &str) -> bool { self.only.is_none_or(|only| only == r#type) }

    /// Without what the viewer has seen, and as long as there is plenty without what waits in the library, which has a row of its own.
    /// - `besides`: what else counts as seen.
    fn suggested_posters<'a>(&self, titles: &'a [Poster], seen: &SeenTitles, besides: Option<&str>) -> Vec<&'a Poster> {
        let new: Vec<&Poster> = titles.iter().filter(|title| is_new(title, seen, besides)).collect();
        self.without_waiting(new, |title| &title.id)
    }

    fn suggested<'a>(&self, titles: impl IntoIterator<Item = &'a AlikeTitle>, seen: &SeenTitles) -> Vec<&'a AlikeTitle> {
        let new = titles.into_iter().filter(|title| {
            self.can_be_seen(title, seen) && !(title.r#type == HomePlan::FILMS && title.minutes.is_some_and(|minutes| minutes <= SHORTEST))
        }).collect();
        self.without_waiting(new, |title| &title.id)
    }

    fn without_waiting<'a, T>(&self, new: Vec<&'a T>, id: impl Fn(&'a T) -> &'a String) -> Vec<&'a T> {
        if self.waiting.is_empty() { return new }
        let others: Vec<&T> = new.iter().copied().filter(|title| !self.waiting.contains(id(title))).collect();
        if others.len() < 12 { new } else { others }
    }

    fn can_be_seen(&self, title: &AlikeTitle, seen: &SeenTitles) -> bool {
        title.poster.is_some() && AlikeOrder::is_out(title, &self.day) && !seen.contains_alike(title)
    }

    fn recent(&self) -> FxHashSet<&str> { self.recent.iter().map(String::as_str).collect() }

    // The ways

    fn mood(&self, key: &str, seen: &SeenTitles) -> Vec<Poster> {
        let Some(ids) = self.taste.table.collections.get(key) else { return Vec::new() };
        self.best(self.taste.table.titles.iter().filter(|title| ids.contains(&title.id) && self.is_wanted(&title.r#type)), seen, 0.0, false, |_| 0.0)
    }

    fn chart(&self, chart: &[AlikeTitle], above: &FxHashSet<String>, seen: &SeenTitles) -> Vec<Poster> {
        let mut top: Vec<&AlikeTitle> = chart.iter().filter(|title| self.is_wanted(&title.r#type) && !above.contains(&title.id)).collect();
        if top.len() < FEWEST { return Vec::new() }
        let mut places: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
        for (place, title) in top.iter().enumerate() { places.entry(&title.id).or_default().push(place) }
        // The table knows more about them.
        for title in &self.taste.table.titles { for place in places.remove(title.id.as_str()).into_iter().flatten() { top[place] = title } }
        let count = top.len() as f64;
        self.best(top, seen, 0.0, true, |place| -0.15 * place as f64 / count)
    }

    /// One that the viewer has seen, and that no row was about.
    fn seen_one(&mut self, all: &[AlikeTitle], seen: &SeenTitles) -> Option<AlikeTitle> {
        let title = self.finished.before.iter().filter(|title| self.is_wanted(&title.r#type)).find(|title| !self.used.contains(&title.id))
            .or_else(|| all.iter().find(|title| AlikeOrder::is_out(title, &self.day) && seen.contains_alike(title) && !self.used.contains(&title.id)))?.clone();
        self.used.insert(title.id.clone());
        Some(title)
    }

    fn fitting(&self, idea: &HomeIdea, all: &[AlikeTitle], above: &FxHashSet<String>, seen: &SeenTitles) -> Vec<Poster> {
        let (table, r#type) = (self.taste.table, idea.pages.first().map(|page| page.r#type));
        if idea.way == Way::Fitting && idea.is_hidden && r#type == Some(HomePlan::FILMS) && self.has_table() {
            // The table knows better than any list which good films few people have seen.
            return self.best(table.titles.iter().filter(|title| {
                // Those from the last years before the ratings end were too young then for many to know them.
                title.r#type == HomePlan::FILMS && title.year().unwrap_or(0) < 2017 && idea.has_genres(title)
                    && table.known(&title.id).is_some_and(|entry| entry.fame < 0.0 && entry.quality >= 66.0)
            }), seen, 0.0, false, |_| 0.0);
        }
        // Of what nobody has rated yet, nobody knows if it is good.
        let from = all.iter().filter(|title| (title.rating.is_some() || table.known(&title.id).is_some()) && !above.contains(&title.id));
        // The lists leave out many good ones of each genre.
        let more = r#type.filter(|_| idea.order == Order::Usual);
        let once = more.map(|r#type| AlikeTitle::once_of(from.clone().chain(table.titles.iter().filter(|title| title.r#type == r#type))));
        let fitting = match &once { Some(once) => idea.fitting(once.iter().map(|title| &**title), &self.day), None => idea.fitting(from, &self.day) };
        // What the row is about still comes first: what is watched now, or what is best.
        let weight = match idea.order { Order::Usual => 0.06, Order::Trend => 0.15, Order::Rating => 0.1 };
        let count = fitting.len().max(1) as f64;
        self.best(fitting, seen, LEAST_QUALITY, idea.way == Way::Chart, |place| -weight * place as f64 / count)
    }

    /// The best of these for the viewer that no row had lately, a little different every day.
    /// - `least`: how good they have to be in the middle.
    /// - `keeps_waiting`: also with what waits in the library, where the row says what everyone watches.
    /// - `extra`: what else counts for a title at its place.
    fn best<'a>(
        &self, titles: impl IntoIterator<Item = &'a AlikeTitle>, seen: &SeenTitles, least: f64, keeps_waiting: bool, extra: impl Fn(usize) -> f64,
    ) -> Vec<Poster> {
        let recent = self.recent();
        let new = titles.into_iter().filter(|title| !recent.contains(title.id.as_str()));
        let new = if keeps_waiting { new.filter(|title| self.can_be_seen(title, seen)).collect() } else { self.suggested(new, seen) };
        let seed = Dice::new(&self.seed);
        let sorted = self.taste.sorted_with(new, |place, title| extra(place) + chance(seed, &title.id));
        let items = TasteOrder::varied(&sorted, MOST, true);
        if items.len() < FEWEST || items.iter().map(|one| one.entry.quality).sum::<f64>() / (items.len() as f64) < least { return Vec::new() }
        items.iter().map(|one| one.title.as_poster()).collect()
    }

    /// The row's name, and films and series in turn, as much of each as the viewer likes. All of them are good, whoever watches them.
    fn picks(&self, all: &[AlikeTitle], seen: &SeenTitles) -> (String, Vec<Poster>) {
        let (taste, table) = (&self.taste, self.taste.table);
        let name = if taste.is_known { tr!("Top picks for you") } else { tr!("Good places to start") };
        let more = table.titles.iter().filter(|title| self.is_wanted(&title.r#type));
        let once = AlikeTitle::once_of(all.iter().chain(more).filter(|title| AlikeOrder::is_out(title, &self.day)));
        let suggested = self.suggested(once.iter().map(|title| &**title), seen);
        if !taste.is_known && let Some(first) = self.firsts(&suggested) { return (name, first) }
        let year: i64 = self.day.get(..4).and_then(|year| year.parse().ok()).unwrap_or(2026);
        // A few fans give a new film a 9, and nobody else has seen it. It takes many who watch it now to be here, and then not in front.
        let is_unproven = |title: &AlikeTitle| self.has_table() && table.known(&title.id).is_none();
        let new = suggested.into_iter().filter(|title| {
            !self.reserved.values().any(|ids| ids.contains(&title.id)) && !self.rest.is_resting(&title.id, &self.day)
                && (title.trend.unwrap_or(0) >= 100 || !is_unproven(title))
        });
        let seed = Dice::new(&self.day);
        let mut sorted = taste.sorted_with(new, |_, title| {
            // The old films among them are the ones that most people have seen long before PPlay. This is the one thing in here that the
            // measure is against, by one title in 150, as it only knows what people had seen.
            let age = if is_unproven(title) { 0.0 } else { 0.05 * (1.0 - (year - title.year().unwrap_or(0)) as f64 / 12.0).max(0.0) };
            age + chance(seed, &title.id) + if taste.is_known { 0.0 } else { 0.05 * table.entry(title).fame }
        });
        sorted.retain(|one| one.entry.quality >= 62.0);
        let (new, sorted): (Vec<Scored>, Vec<Scored>) = sorted.into_iter().partition(|one| is_unproven(one.title));
        let unproven = TasteOrder::varied(&new, 2, true);
        let room = MOST - unproven.len();
        let fit = |one: &Scored| taste.fit(&one.entry.place);
        let some = |r#type: &str, count: usize, least: Option<f64>| {
            let titles: Vec<Scored> = sorted.iter().filter(|one| one.title.r#type == r#type && least.is_none_or(|least| fit(one) >= least)).copied().collect();
            TasteOrder::varied(&titles, count, true)
        };
        let mut row = if let Some(only) = self.only { some(only, room, None) } else {
            // What they like more of, and the other kind.
            let is_series = taste.series_share >= 0.5;
            let (share, kinds) = if is_series {
                (taste.series_share, [HomePlan::SERIES, HomePlan::FILMS])
            } else {
                (1.0 - taste.series_share, [HomePlan::FILMS, HomePlan::SERIES])
            };
            let mut most = some(kinds[0], (room as f64 * share).round() as usize, None);
            let mut fewer = some(kinds[1], room - most.len(), None);
            // Whoever only watches Korean series doesn't want a third of the row to be American films.
            let mut fits: Vec<f64> = most.iter().map(fit).collect();
            fits.sort_by(f64::total_cmp);
            let holds_back = taste.is_known && share > 0.5 && !fits.is_empty();
            if holds_back {
                fewer = some(kinds[1], room - most.len(), Some(0.6 * fits[fits.len() / 2]));
                if fewer.len() < 4 {
                    let mut closest: Vec<(Scored, f64)> = sorted.iter().filter(|one| one.title.r#type == kinds[1]).map(|one| (*one, fit(one))).collect();
                    closest.sort_by(|one, other| other.1.total_cmp(&one.1));
                    fewer = TasteOrder::varied(&closest.iter().take(8).map(|one| one.0).collect::<Vec<_>>(), 4, true);
                }
                most = some(kinds[0], room - fewer.len(), None);
            }
            // The first two are what they like most.
            let front = if holds_back { most.len().min(2) } else { 0 };
            let (front, rest) = most.split_at(front);
            let spread = |titles: &[Scored<'_>], shift: f64| (0..titles.len()).map(|place| (place as f64 + shift) / titles.len() as f64).collect::<Vec<_>>();
            let mut mixed: Vec<(f64, Scored)> = spread(rest, 0.49).into_iter().zip(rest.iter().copied())
                .chain(spread(&fewer, 0.5).into_iter().zip(fewer.iter().copied())).collect();
            mixed.sort_by(|one, other| one.0.total_cmp(&other.0));
            front.iter().copied().chain(mixed.into_iter().map(|one| one.1)).collect()
        };
        for (title, place) in unproven.into_iter().zip([7, 14]) { row.insert(place.min(row.len()), title) }
        (name, if row.len() < FEWEST { Vec::new() } else { row.iter().map(|one| one.title.as_poster()).collect() })
    }

    /// Nobody knows what someone new likes, so they get what most people do. `None` when they have seen nearly all of it.
    fn firsts(&self, titles: &[&AlikeTitle]) -> Option<Vec<Poster>> {
        let mut known: FxHashMap<&str, &AlikeTitle> = FxHashMap::with_capacity_and_hasher(titles.len(), Default::default());
        for title in titles { known.entry(&title.id).or_insert(title); }
        let some = |r#type: &str, count: usize| -> Vec<Poster> {
            self.start.ids(r#type, &self.day).iter().filter_map(|id| known.get(id)).take(count).map(|title| title.as_poster()).collect()
        };
        let row = if let Some(only) = self.only { some(only, MOST) } else {
            let (mut films, mut series) = (some(HomePlan::FILMS, MOST / 2).into_iter(), some(HomePlan::SERIES, MOST / 2).into_iter());
            let mut row = Vec::with_capacity(MOST);
            for _ in 0..MOST / 2 { row.extend(films.next().into_iter().chain(series.next())) }
            row
        };
        if row.len() < FEWEST { None } else { Some(row) }
    }

    /// In their order. Those that didn't just stand in another row, and then a few that did.
    fn pick(&self, titles: Vec<Poster>, seen: &SeenTitles, besides: Option<&str>, how: Picking) -> Vec<Poster> {
        let mut all = if how.keeps_waiting {
            titles.iter().filter(|title| is_new(title, seen, besides)).collect()
        } else {
            self.suggested_posters(&titles, seen, besides)
        };
        all.truncate(MOST * 2);
        let recent = self.recent();
        let (mut items, mut old): (Vec<&Poster>, Vec<&Poster>) = all.into_iter().partition(|title| !recent.contains(title.id.as_str()));
        items.truncate(MOST);
        old.truncate(how.again.min(MOST - items.len()));
        if items.len() < how.new || items.len() + old.len() < how.fewest { return Vec::new() }
        items.append(&mut old);
        items.into_iter().cloned().collect()
    }

    /// A row about whoever is in most of these titles and had no row yet, with its name. Empty when there is nobody.
    fn person(&mut self, all: &[AlikeTitle], seen: &SeenTitles) -> Option<(String, Vec<Poster>)> {
        let titles: Vec<&AlikeTitle> = all.iter().filter(|title| AlikeOrder::is_out(title, &self.day)).collect();
        let Some((name, is_maker, places)) = self.most_seen(&titles) else { return Some((String::new(), Vec::new())) };
        let titles = places.iter().map(|place| titles[*place]);
        let sorted: Vec<Poster> = self.taste.sorted(titles.clone()).iter().map(|one| one.title.as_poster()).collect();
        self.used.insert(name.to_owned());
        self.shared.extend(titles.map(|title| title.id.clone()));
        let words = if is_maker { tr!("Made by %@", name) } else { tr!("Starring %@", name) };
        Some((words, self.pick(sorted, seen, None, Picking { fewest: 5, new: 0, again: MORE_AGAIN, keeps_waiting: false })))
    }

    fn most_seen<'a>(&self, titles: &[&'a AlikeTitle]) -> Option<(&'a str, bool, Vec<usize>)> {
        let (mut makers, mut cast) = (FxHashMap::<&str, Vec<usize>>::default(), FxHashMap::<&str, Vec<usize>>::default());
        for (place, title) in titles.iter().enumerate() {
            for name in &title.makers { makers.entry(name).or_default().push(place) }
            for name in &title.cast { cast.entry(name).or_default().push(place) }
        }
        // Of someone the viewer likes rather than of whoever made most.
        let score = |places: &[usize]| {
            let count = places.len() as f64;
            if !self.taste.is_known { return count }
            places.iter().map(|place| self.taste.scored(titles[*place]).score).sum::<f64>() / count + 0.01 * count.min(10.0)
        };
        let best = |all: FxHashMap<&'a str, Vec<usize>>| {
            all.into_iter().filter(|(name, places)| {
                places.len() >= 5 && !self.used.contains(*name) && !DREW.contains(name) && places.iter()
                    .filter(|place| !self.shared.contains(&titles[**place].id)).count() * 2 > places.len()
            }).map(|(name, places)| (score(&places), name, places)).max_by(|one, other| one.0.total_cmp(&other.0).then_with(|| other.1.cmp(one.1)))
        };
        let (maker, player) = (best(makers), best(cast));
        match player {
            Some((_, name, places)) if places.len() >= maker.as_ref().map_or(0, |maker| maker.2.len()) => Some((name, false, places)),
            _ => maker.map(|(_, name, places)| (name, true, places)),
        }
    }
}

fn is_new(title: &Poster, seen: &SeenTitles, besides: Option<&str>) -> bool { title.poster.is_some() && besides != Some(title.id.as_str()) && !seen.contains_poster(title) }

/// Enough to change places with a neighbour from one day to the next.
fn chance(seed: Dice, id: &str) -> f64 { seed.and(id).number(0.05) }
