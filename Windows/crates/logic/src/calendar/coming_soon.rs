//! What comes out soon of the series in the library, for whoever isn't looking at the calendar.

use super::{CalendarWords, MonthOfYear};
use crate::anime::AnimeCounts;
use crate::core::{CalendarMonth, Coming, Core, CoreCommand, LoadState, Phase};
use crate::platform::Lane;
use pplay_base::{Calendar, Date, Signal, blocking, channel, exec, places, shared, spawn, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

type Months = Arc<Vec<CalendarMonth>>;
type Library = Arc<FxHashSet<String>>;

/// What comes out soon of the series in the library, for whoever isn't looking at the calendar. The core has one month open at a time, so everybody but the
/// calendar's own page asks here. Window's thread only.
#[derive(Clone)]
pub struct ComingSoon(Rc<Inner>);

struct Latest { months: Months, at: Date, library: Library }

struct Inner {
    episodes: Signal<Arc<Vec<Coming>>>,
    file: PathBuf,
    latest: RefCell<Option<Latest>>,
    /// Those who wait for the one that asks.
    asking: RefCell<Option<Vec<exec::Sender<Option<Months>>>>>,
    disk: Lane,
}

shared!(ComingSoon);

/// The library or the add-ons may know more after this.
const LASTS: f64 = 6.0 * 60.0 * 60.0;
/// Enough for a launch in some days that has no connection.
const AHEAD: i64 = 15;
/// The file counts its seconds from the beginning of 2001.
const FROM_2001: f64 = 978_307_200.0;

fn moved(mut episodes: Vec<Coming>, seconds: f64) -> Vec<Coming> {
    for episode in &mut episodes { episode.released = Date::from_1970(episode.released.since_1970() + seconds) }
    episodes
}

impl ComingSoon {
    fn new() -> ComingSoon {
        #[cfg(debug_assertions)]
        if crate::core::Demo::is_on() { return ComingSoon::with(crate::core::Demo::folder().join("ComingSoon.json")) }
        ComingSoon::with(places::cache().join("ComingSoon.json"))
    }

    /// The file is small, and Home begins with what is in it.
    pub fn with(file: PathBuf) -> ComingSoon {
        let saved: Vec<Coming> = std::fs::read(&file).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
        let episodes = Signal::new(Arc::new(moved(saved, FROM_2001)));
        ComingSoon(Rc::new(Inner { episodes, file, latest: RefCell::default(), asking: RefCell::default(), disk: Lane::default() }))
    }

    /// Of the next weeks, in order. The last launch's, until there is an answer.
    pub fn episodes(&self) -> Arc<Vec<Coming>> { self.0.episodes.get() }

    /// What it knows of this library and isn't too old.
    fn latest(&self, library: &Library, now: Date) -> Option<Months> {
        self.0.latest.borrow().as_ref().filter(|latest| latest.library == *library && now - latest.at < LASTS).map(|latest| latest.months.clone())
    }

    /// This month and the next. `None` when the core or the add-ons have no answer.
    /// - `is_taken`: the page with the calendar is on screen, and that comes first.
    pub async fn months(&self, core: &'static Core, is_taken: impl Fn() -> bool + 'static) -> Option<Months> {
        if core.phase.peek() != Phase::Ready || core.is_offline.peek() || is_taken() { return None }
        let (this, library) = (MonthOfYear::of(Date::now(), &Calendar::viewers()), core.saved.peek());
        if let Some(months) = self.latest(&library, Date::now()).filter(|months| months.first().is_some_and(|first| MonthOfYear::from(first) == this)) { return Some(months) }
        let (sender, mut answer) = channel();
        let is_first = self.0.asking.borrow().is_none();
        self.0.asking.borrow_mut().get_or_insert_default().push(sender);
        if is_first {
            let soon = self.clone();
            spawn(async move {
                let months = ask([this, this.moved(1)], core, is_taken).await.map(Arc::new);
                let waiting = soon.0.asking.take().unwrap_or_default();
                if let Some(months) = &months { soon.take_all(months.clone(), library) }
                for one in waiting { one.send(months.clone()) }
            });
        }
        answer.next().await.flatten()
    }

    /// What there is to show before the core has an answer. The last launch's only has the next days.
    pub fn known(&self, library: &Library, now: Date, calendar: &Calendar) -> Vec<CalendarMonth> {
        if let Some(months) = self.latest(library, now) { return (*months).clone() }
        let mut months: FxHashMap<MonthOfYear, Vec<Coming>> = FxHashMap::default();
        for episode in self.0.episodes.peek().iter().filter(|episode| library.contains(&episode.title)) {
            months.entry(MonthOfYear::of(episode.released, calendar)).or_default().push(episode.clone());
        }
        months.into_iter().map(|(month, episodes)| CalendarMonth { year: month.year, month: month.month, state: LoadState::Loading, problem: None, episodes }).collect()
    }

    /// The calendar's own page asked, so Home needn't.
    pub fn take(&self, months: Vec<CalendarMonth>, library: Library) { self.take_all(Arc::new(months), library) }

    fn take_all(&self, months: Months, library: Library) {
        let next = ComingSoon::soon(&months, Date::now(), &Calendar::viewers());
        *self.0.latest.borrow_mut() = Some(Latest { months, at: Date::now(), library });
        self.keep(next);
    }

    fn keep(&self, next: Vec<Coming>) {
        if self.0.episodes.peek_with(|episodes| **episodes == next) { return }
        let (episodes, file) = (Arc::new(next), self.0.file.clone());
        self.0.episodes.set(episodes.clone());
        drop(self.0.disk.add(async move {
            blocking(move || {
                if let Ok(data) = serde_json::to_vec(&moved((*episodes).clone(), -FROM_2001)) { let _ = places::write_whole(&file, &data); }
            }).await
        }));
    }

    /// From today on. The months overlap by a day, and a season of 0 has the specials.
    pub fn soon(months: &[CalendarMonth], now: Date, calendar: &Calendar) -> Vec<Coming> {
        let (today, end, mut seen) = (calendar.start_of_day(now), calendar.day(now, AHEAD), FxHashSet::default());
        let mut soon: Vec<Coming> = months.iter().flat_map(|month| &month.episodes)
            .filter(|one| one.released >= today && one.released < end && one.season != Some(0) && seen.insert(one.id.as_str())).cloned().collect();
        soon.sort_by(|one, other| one.released.since_1970().total_cmp(&other.released.since_1970()).then_with(|| one.id.cmp(&other.id)));
        soon
    }

    /// For Home's row, once the app is quiet: whenever the row is wanted, the core is ready, the window is in front, there is a connection and something in
    /// the library, and again when one of these changes.
    pub async fn ask_when_quiet(&self, core: &'static Core, is_taken: impl Fn() -> bool + 'static) {
        if core.saved.peek_with(|saved| saved.is_empty()) { return }
        // Home's own rows and pictures come first.
        exec::seconds(3.0).await;
        self.months(core, is_taken).await;
    }

    /// For tests.
    pub async fn flush(&self) { self.0.disk.flush().await }
}

/// Half of it would be taken for all of it.
async fn ask(months: [MonthOfYear; 2], core: &Core, is_taken: impl Fn() -> bool) -> Option<Vec<CalendarMonth>> {
    let mut found = Vec::with_capacity(months.len());
    for month in months {
        let Some(answer) = answer(month, core, &is_taken).await else { break };
        found.push((*answer).clone());
    }
    if !is_taken() { core.send(CoreCommand::CloseCalendar {}) }
    (found.len() == months.len()).then_some(found)
}

async fn answer(month: MonthOfYear, core: &Core, is_taken: &impl Fn() -> bool) -> Option<Arc<CalendarMonth>> {
    core.send(month.opens());
    for _ in 0..150 {
        exec::millis(200).await;
        if is_taken() { return None }
        let Some(answer) = core.calendar.peek().filter(|answer| MonthOfYear::from(&**answer) == month) else { continue };
        match answer.state {
            LoadState::Ready | LoadState::Empty => return Some(answer),
            LoadState::Failed => return None,
            LoadState::Waiting | LoadState::Loading => {}
        }
    }
    None
}

impl MonthOfYear {
    /// Asks the core for it.
    pub fn opens(self) -> CoreCommand { CoreCommand::OpenCalendar { year: self.year.try_into().ok(), month: self.month.try_into().ok() } }
}

/// The next episode of a series, or all of those that come out on one day.
#[derive(Clone, Debug, PartialEq)]
pub struct ComingUp {
    pub episode: Coming,
    /// At its start.
    pub day: Date,
    pub count: usize,
}

impl ComingUp {
    pub fn id(&self) -> &str { &self.episode.title }

    /// Each series once, for today and the six days after it, in which every weekday is there once.
    /// - `library`: the ids in it. What was taken out since then is left out.
    pub fn week(episodes: &[Coming], library: &FxHashSet<String>, now: Date, calendar: &Calendar) -> Vec<ComingUp> {
        let (today, end) = (calendar.start_of_day(now), calendar.day(now, 7));
        let mut found: Vec<ComingUp> = Vec::new();
        for episode in episodes.iter().filter(|one| one.released >= today && one.released < end && library.contains(&one.title)) {
            let day = calendar.start_of_day(episode.released);
            match found.iter_mut().find(|known| known.episode.title == episode.title) {
                Some(known) => if known.day == day { known.count += 1 },
                None => found.push(ComingUp { episode: episode.clone(), day, count: 1 }),
            }
        }
        found
    }

    /// "Today", "Tomorrow" or "Wednesday"
    pub fn when(&self, now: Date, calendar: &Calendar) -> String {
        if self.day == calendar.day(now, 0) { tr!("Today") }
            else if self.day == calendar.day(now, 1) { tr!("Tomorrow") }
            else { CalendarWords::weekday_name(self.day, calendar) }
    }

    /// "S2 E5", "3 episodes" or, for its first, "Season 2"
    pub fn what(&self) -> String {
        if self.count > 1 { return CalendarWords::count(self.count) }
        let episode = &self.episode;
        if let Some(season) = episode.season.filter(|_| episode.episode == Some(1)) { return tr!("Season %@", season) }
        AnimeCounts::shared().number(&episode.title, episode.season, episode.episode).unwrap_or_else(|| tr!("New episode"))
    }

    pub fn spoken(&self, when: &str) -> String { format!("{}, {}, {when}", self.episode.name, self.what()) }
}
