//! Messages from Windows: an episode came out, a download is here.

use crate::calendar::{CalendarWords, ComingSoon};
use crate::core::{CalendarMonth, Coming, Core, Phase};
use crate::downloads::Download;
use crate::platform::Later;
use crate::shell::TitleRef;
use pplay_base::{Calendar, Date, Settings, Signal, shared, tr, untracked};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// A message from the system, with what it opens when it is clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// A new one with the same name takes the place of the old one.
    pub id: String,
    pub title: String,
    pub text: String,
    /// `None` for at once.
    pub date: Option<Date>,
    /// Without a title, the downloads.
    pub opens: Option<TitleRef>,
}

/// What Notices needs of the system.
pub trait NoteCenter {
    /// False if the viewer has turned them off in Windows.
    fn ask(&self) -> Later<bool>;
    /// The names of those whose time hasn't come.
    fn waiting(&self) -> Later<Vec<String>>;
    fn put(&self, note: Note) -> Later<()>;
    fn remove(&self, ids: Vec<String>) -> Later<()>;
}

/// For as long as nobody shows them.
pub struct NoNotes;

impl NoteCenter for NoNotes {
    fn ask(&self) -> Later<bool> { Box::pin(async { false }) }
    fn waiting(&self) -> Later<Vec<String>> { Box::pin(async { vec![] }) }
    fn put(&self, _: Note) -> Later<()> { Box::pin(async {}) }
    fn remove(&self, _: Vec<String>) -> Later<()> { Box::pin(async {}) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeSubject { Episodes, Downloads }

impl NoticeSubject {
    pub const ALL: [NoticeSubject; 2] = [NoticeSubject::Episodes, NoticeSubject::Downloads];
    pub fn key(self) -> &'static str { match self { NoticeSubject::Episodes => "TellsNewEpisodes", NoticeSubject::Downloads => "TellsDownloads" } }
}

/// The library or the add-ons may know more after this.
const LASTS: f64 = 6.0 * 60.0 * 60.0;
const EPISODES: &str = "episode ";
/// The system keeps no more than 64.
const MOST: usize = 50;
/// Nobody wants to be woken for an episode.
const MORNING: i64 = 9;
const NIGHT: i64 = 22;

/// Says when an episode comes out and when a download is here, also while PPlay is closed. Both are off until the viewer wants them. No server is needed:
/// the episodes of the next weeks are given to the system beforehand.
pub struct Notices {
    wanted: Signal<FxHashSet<NoticeSubject>>,
    is_refused: Signal<bool>,
    center: RefCell<Rc<dyn NoteCenter>>,
    planned: RefCell<Option<(Date, Arc<FxHashSet<String>>)>>,
}

shared!(Notices);

impl Notices {
    fn new() -> Notices { Notices::with(Rc::new(NoNotes)) }

    pub fn with(center: Rc<dyn NoteCenter>) -> Notices {
        let wanted = untracked(|| NoticeSubject::ALL.into_iter().filter(|subject| Settings::bool(subject.key()).unwrap_or(false)).collect());
        Notices { wanted: Signal::new(wanted), is_refused: Signal::new(false), center: RefCell::new(center), planned: RefCell::default() }
    }

    /// Who shows them.
    pub fn set_center(&self, center: Rc<dyn NoteCenter>) { *self.center.borrow_mut() = center }

    pub fn wants(&self, subject: NoticeSubject) -> bool { self.wanted.with(|wanted| wanted.contains(&subject)) }
    fn wants_now(&self, subject: NoticeSubject) -> bool { self.wanted.peek_with(|wanted| wanted.contains(&subject)) }
    /// The system doesn't let PPlay say anything.
    pub fn is_refused(&self) -> bool { self.is_refused.get() }

    /// It is over once the system has answered, if it was asked.
    pub async fn set(&self, subject: NoticeSubject, is_on: bool) {
        let center = self.center.borrow().clone();
        if is_on {
            // It moves at once, and back if the system refuses.
            self.wanted.update(|wanted| { wanted.insert(subject); });
            let is_refused = !center.ask().await;
            self.is_refused.set(is_refused);
            if is_refused { self.wanted.update(|wanted| { wanted.remove(&subject); }) }
        } else { self.wanted.update(|wanted| { wanted.remove(&subject); }) }
        Settings::set(subject.key(), self.wants_now(subject));
        if subject != NoticeSubject::Episodes || self.wants_now(subject) { return }
        *self.planned.borrow_mut() = None;
        let old = center.waiting().await.into_iter().filter(|id| id.starts_with(EPISODES)).collect();
        center.remove(old).await;
    }

    // Downloads

    pub async fn say(&self, download: &Download) {
        if !self.wants_now(NoticeSubject::Downloads) { return }
        let center = self.center.borrow().clone();
        center.put(Notices::note(download)).await;
    }

    pub fn note(download: &Download) -> Note {
        // The episodes of one series take each other's place, or a season would fill the screen.
        Note {
            id: format!("download {}", download.title.id), title: download.title.name.clone(),
            text: download.episode().map_or_else(|| tr!("Ready to watch."), |episode| tr!("Season %@, episode %@ is ready to watch.", episode.season, episode.episode)),
            date: None, opens: None,
        }
    }

    // Episodes

    /// Gives the system what comes out this month and the next. Does nothing if that was done lately for the same library.
    /// - `is_taken`: the page with the calendar is on screen. The core has only one, and that page comes first.
    pub async fn plan(&self, core: &'static Core, is_taken: impl Fn() -> bool + 'static) {
        if !self.wants_now(NoticeSubject::Episodes) || core.phase.peek() != Phase::Ready || core.is_offline.peek() || is_taken() { return }
        let library = core.saved.peek();
        if self.planned.borrow().as_ref().is_some_and(|(at, planned)| *planned == library && at.age() < LASTS) { return }
        let Some(months) = ComingSoon::shared().months(core, is_taken).await else { return };
        self.give(Notices::notes(&months, Date::now(), &Calendar::viewers())).await;
        *self.planned.borrow_mut() = Some((Date::now(), library));
    }

    pub async fn give(&self, notes: Vec<Note>) {
        let center = self.center.borrow().clone();
        let ids: FxHashSet<&str> = notes.iter().map(|note| note.id.as_str()).collect();
        let old = center.waiting().await.into_iter().filter(|id| id.starts_with(EPISODES) && !ids.contains(id.as_str())).collect();
        center.remove(old).await;
        // It may have been turned off while the core was asked.
        if !self.wants_now(NoticeSubject::Episodes) { return }
        for note in notes { center.put(note).await }
    }

    /// One for each series and day. What comes out at night is told in the morning.
    pub fn notes(months: &[CalendarMonth], now: Date, calendar: &Calendar) -> Vec<Note> {
        let (mut seen, mut notes, mut counts) = (FxHashSet::default(), Vec::<Note>::new(), FxHashMap::<String, i64>::default());
        // The months overlap by a day. A season of 0 has the specials.
        let mut coming: Vec<&Coming> =
            months.iter().flat_map(|month| month.episodes.iter()).filter(|one| now < one.released && one.season != Some(0) && seen.insert(one.id.as_str())).collect();
        coming.sort_by(|one, other| one.released.since_1970().total_cmp(&other.released.since_1970()));
        for episode in coming {
            let date = told(episode.released, calendar);
            let id = format!("{EPISODES}{} {}", episode.title, calendar.start_of_day(date).since_1970() as i64);
            let count = counts.entry(id.clone()).or_default();
            *count += 1;
            if let Some(there) = notes.iter_mut().find(|note| note.id == id) { there.text = tr!("%lld new episodes are out.", count = *count); continue }
            let detail = CalendarWords::detail(episode);
            let text = if detail.is_empty() { tr!("A new episode is out.") } else { tr!("%@ is out.", detail) };
            notes.push(Note { id, title: episode.name.clone(), text, date: Some(date), opens: Some(episode.as_ref()) });
        }
        notes.truncate(MOST);
        notes
    }
}

fn told(released: Date, calendar: &Calendar) -> Date {
    let hour = calendar.hour(released);
    if (MORNING..NIGHT).contains(&hour) { return released }
    let next = calendar.day(released, if hour < MORNING { 0 } else { 1 });
    let parts = calendar.parts(next);
    calendar.date(parts.year, parts.month, parts.day, MORNING, 0, 0).unwrap_or(released)
}
