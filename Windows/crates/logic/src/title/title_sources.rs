//! What a title's page knows about the sources of what it plays next, and what it asks the core for.

use super::{DataLimit, DearData, KeptSources, SourceAim, SourceChoice, SourceChooser, SourceTaste};
use crate::anime::{AnimeAdvice, ReleaseAdvice};
use crate::core::{AccountState, Core, CoreCommand, Phase, SourceKind, Sources, Title};
use crate::shell::TitleRef;
use pplay_base::signal::Effect;
use pplay_base::{Signal, TaskSlot, clock, exec, untracked};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// `Showing.waits`: slow add-ons get the first of these. After that the best source so far plays, if it is a good one. After the second any that
/// plays without trouble will do, and after the third a heavy one too.
pub(crate) const WAITS: [Duration; 3] = [Duration::from_millis(2500), Duration::from_secs(5), Duration::from_secs(8)];

#[derive(Clone, Debug, PartialEq)]
pub enum SourceStep {
    /// So many add-ons are being asked. 0 while that isn't known.
    Asking(usize),
    Found(SourceChoice),
    /// There are only pages for the browser.
    Elsewhere(usize),
    Nothing(usize),
    /// The viewer has none that has much to play, and those that everyone begins with don't have this. At most there are pages for the browser.
    NoAddons { has_pages: bool },
}

/// What a title's page knows about the sources of what it plays next. Only the button and the line under it read this, so the
/// rest of the page stays as it is while add-ons answer.
pub struct TitleSources {
    pub step: Signal<SourceStep>,
    video: RefCell<Option<String>>,
    /// It may start now. One without a hardware decoder waits for what the other add-ons have.
    is_ready: Cell<bool>,
    /// After so much patience, as the film's own screen counts it. `None` for one that waits for every add-on.
    starts_after: Cell<Option<usize>>,
    /// The core still has these sources open, so the one that was found can be played.
    is_open: Cell<bool>,
    /// Nothing better is to be expected.
    is_settled: Cell<bool>,
    /// When the first answer was read.
    since: Cell<Option<Instant>>,
}

impl Default for TitleSources {
    fn default() -> TitleSources {
        TitleSources { step: Signal::new(SourceStep::Asking(0)), video: RefCell::default(), is_ready: Cell::default(), starts_after: Cell::default(),
                       is_open: Cell::default(), is_settled: Cell::default(), since: Cell::default() }
    }
}

impl TitleSources {
    pub fn best(&self) -> Option<SourceChoice> {
        if !self.is_open.get() || !self.is_ready.get() { self.step.state().note(); return None }
        self.step.with(|step| match step { SourceStep::Found(choice) => Some(choice.clone()), _ => None })
    }

    /// What Play starts at once. `None` while the other add-ons still have time to bring a better one.
    pub fn ready(&self) -> Option<SourceChoice> {
        if self.is_settled.get() { return self.best() }
        let (since, starts_after) = (self.since.get()?, self.starts_after.get()?);
        if clock::now() - since > WAITS[starts_after - 1] { self.best() } else { None }
    }

    /// The add-ons have answered, and PPlay can't play any of it.
    pub fn is_hopeless(&self) -> bool { self.step.with(|step| !matches!(step, SourceStep::Asking(_) | SourceStep::Found(_))) }

    /// Another add-on has to come first, and asking again doesn't help.
    pub fn lacks_addons(&self) -> bool { self.step.with(|step| matches!(step, SourceStep::NoAddons { .. })) }

    /// Forgets what was found for another episode. For the same one it stays in view until there is something newer.
    pub(super) fn aim(&self, video: Option<&str>, is_open: bool) {
        if video != self.video.borrow().as_deref() {
            self.step.set(SourceStep::Asking(0));
            self.since.set(None);
            *self.video.borrow_mut() = video.map(str::to_owned);
        }
        if !is_open { self.is_open.set(false) }
    }

    pub(super) fn read(&self, sources: &Sources, ranked: &[SourceChoice], taste: &SourceTaste, has_much: bool) {
        let best = ranked.first();
        self.is_open.set(true);
        self.since.set(self.since.get().or_else(|| Some(clock::now())));
        self.is_settled.set(best.is_some_and(|best| SourceChooser::is_settled(sources, best, taste)));
        self.is_ready.set(best.is_some_and(SourceChooser::is_easy) || SourceChooser::has_answered(sources));
        self.starts_after.set(best.and_then(|best| (1..=WAITS.len()).find(|patience| SourceChooser::may_start(best, *patience, taste))));
        self.step.set(TitleSources::step_of(sources, best, has_much));
    }

    /// - `has_much`: one of the viewer's add-ons has films or series that play, or it isn't known yet whether one does.
    pub fn step_of(sources: &Sources, best: Option<&SourceChoice>, has_much: bool) -> SourceStep {
        let count = sources.groups.len();
        if let Some(best) = best { return SourceStep::Found(best.clone()) }
        // Old films come from one that everyone has, but only after a moment.
        if !SourceChooser::has_answered(sources) { return SourceStep::Asking(count) }
        let has_pages = sources.groups.iter().any(|group| group.items.iter().any(|item| item.kind == SourceKind::Page));
        if !has_much { return SourceStep::NoAddons { has_pages } }
        if has_pages { SourceStep::Elsewhere(count) } else { SourceStep::Nothing(count) }
    }
}

/// What the order of a title's sources follows from.
#[derive(Clone)]
struct Now {
    aim: SourceAim,
    limit: DataLimit,
    video: Option<String>,
    sources: Option<Arc<Sources>>,
    advice: Option<ReleaseAdvice>,
    hints: Vec<String>,
    kept: i64,
    has_much: bool,
}

impl PartialEq for Now {
    fn eq(&self, other: &Now) -> bool {
        (self.aim, self.limit, self.kept, self.has_much) == (other.aim, other.limit, other.kept, other.has_much) && self.video == other.video
            && self.advice == other.advice && self.hints == other.hints && are_same(&self.sources, &other.sources)
    }
}

/// The same hundreds of sources don't have to be looked at to know that they are the same.
pub(super) fn are_same(one: &Option<Arc<Sources>>, other: &Option<Arc<Sources>>) -> bool {
    match (one, other) { (Some(one), Some(other)) => Arc::ptr_eq(one, other) || one == other, (None, None) => true, _ => false }
}

/// Follows the core's sources for one title, for as long as it is kept.
pub struct SourcesReader { _follows: Effect, _advice: AsksForAdvice }

impl SourcesReader {
    /// - `video`: the film or episode that the page plays next.
    /// - `waits`: the episode that comes next isn't known yet.
    pub fn new(core: &'static Core, title: TitleRef, video: impl Fn() -> Option<String> + 'static, waits: impl Fn() -> bool + 'static,
               found: Rc<TitleSources>) -> SourcesReader {
        let video = Rc::new(video);
        let advice = AsksForAdvice::new(core, title.clone(), { let video = video.clone(); move || video() });
        let (last, work) = (RefCell::new(None), TaskSlot::new());
        let follows = Effect::new(move || {
            let video = video();
            let now = Now {
                aim: SourceAim::saved(), limit: DearData::shared().limit(), sources: if waits() { None } else { core.sources_of(&title, video.as_deref()) },
                advice: AnimeAdvice::shared().known(Some(video.as_deref().unwrap_or(&title.id))), hints: core.source_hints(&title),
                    kept: KeptSources::changes(),
                has_much: core.may_have_much(), video,
            };
            if last.borrow().as_ref() == Some(&now) { return }
            *last.borrow_mut() = Some(now.clone());
            let (title, found) = (title.clone(), found.clone());
            work.start(async move {
                found.aim(now.video.as_deref(), now.sources.is_some());
                let Some(sources) = now.sources else { return };
                let taste = SourceTaste::saved(&title, now.video.as_deref(), now.aim, core.open_title(&title).and_then(|open| open.details.clone()).as_ref());
                let ranked = SourceChooser::ranked_away(sources.clone(), taste.clone(), FxHashSet::default()).await;
                found.read(&sources, &ranked, &taste, now.has_much);
            });
        });
        SourcesReader { _follows: follows, _advice: advice }
    }
}

/// Finds out which copies of an anime are the best, for as long as it is kept.
pub struct AsksForAdvice { _follows: Effect }

impl AsksForAdvice {
    pub fn new(core: &'static Core, title: TitleRef, video: impl Fn() -> Option<String> + 'static) -> AsksForAdvice {
        let (last, work) = (RefCell::new(None), TaskSlot::new());
        AsksForAdvice { _follows: Effect::new(move || {
            let asked = (video().unwrap_or_else(|| title.id.clone()), core.genres_of(&title));
            if last.borrow().as_ref() == Some(&asked) { return }
            *last.borrow_mut() = Some(asked.clone());
            work.start(async move { AnimeAdvice::shared().ask(&asked.0, &asked.1).await; });
        }) }
    }
}

impl Core {
    /// What the core knows of a title, if that is the one that is open. It can be another page's.
    pub fn open_title(&self, title: &TitleRef) -> Option<Arc<Title>> { self.title.get().filter(|open| open.id == title.id && open.r#type == title.r#type) }

    pub fn is_at(&self, title: &TitleRef) -> bool {
        self.title.with(|open| open.as_ref().is_some_and(|open| open.id == title.id && open.r#type == title.r#type))
    }

    /// Empty until its details are here.
    pub fn genres_of(&self, title: &TitleRef) -> Vec<String> {
        self.open_title(title).and_then(|open| open.details.as_ref().map(|details| details.genres.clone())).unwrap_or_default()
    }

    /// What of the details has a say in the order of the sources: when it came out, where it was made, and whether it is anime.
    pub fn source_hints(&self, title: &TitleRef) -> Vec<String> {
        let open = self.open_title(title);
        let Some(details) = open.as_ref().and_then(|open| open.details.as_ref()) else { return vec![] };
        std::iter::once(details.release.clone().unwrap_or_default()).chain(details.countries.iter().cloned()).chain(details.genres.iter().cloned()).collect()
    }

    /// Also while it isn't known: an account whose add-ons didn't load can have some, and nobody should be told to add one then.
    pub fn may_have_much(&self) -> bool {
        self.gives_sources() || self.phase.get() != Phase::Ready
            || self.account.with(|account| account.addons_failed || account.state == AccountState::SigningIn)
    }

    /// The sources of a film or episode, if those are the ones that are open.
    pub fn sources_of(&self, title: &TitleRef, video: Option<&str>) -> Option<Arc<Sources>> {
        if !self.is_at(title) { return None }
        self.sources.get().filter(|sources| video.is_none_or(|video| sources.video == video))
    }

    pub fn ask_for_title(&self, title: &TitleRef, video: Option<&str>) {
        self.send(CoreCommand::OpenTitle { r#type: title.r#type.clone(), id: title.id.clone(), video: video.map(str::to_owned) })
    }

    /// The core keeps the answers it has for as long as the title is open.
    pub fn ask_again_for_title(&self, title: &TitleRef, video: Option<&str>) {
        self.send(CoreCommand::CloseTitle {});
        self.ask_for_title(title, video);
    }
}

/// Sees to it that the core has a page's title open, with the sources of what plays next, for as long as it is kept.
pub struct AsksForSources { _follows: Effect }

/// What the page is at, for `AsksForSources`.
pub struct PageStand {
    pub is_on_screen: Box<dyn Fn() -> bool>,
    /// The core is needed for another episode: one was picked, or is about to download.
    pub is_busy: Box<dyn Fn() -> bool>,
    /// A film that is showing needs the title it belongs to.
    pub is_covered: Box<dyn Fn() -> bool>,
}

impl AsksForSources {
    pub fn new(core: &'static Core, title: TitleRef, video: impl Fn() -> Option<String> + 'static, page: PageStand) -> AsksForSources {
        let (title, video): (_, Rc<dyn Fn() -> Option<String>>) = (Rc::new(title), Rc::new(video));
        let (was_shown, last_video) = (Cell::new(None), RefCell::new(None));
        let (last_open, later) = (RefCell::new(None), TaskSlot::new());
        let (last_back, back) = (Cell::new(None), TaskSlot::new());
        // There was no connection since it last asked.
        let was_offline = Rc::new(Cell::new(false));
        AsksForSources { _follows: Effect::new(move || {
            let (is_shown, is_busy, is_covered, now) = ((page.is_on_screen)(), (page.is_busy)(), (page.is_covered)(), video());
            let (open, is_offline) = (core.title.with(|open| open.as_ref().map(|open| (open.id.clone(), open.r#type.clone()))), core.is_offline.get());
            let is_free = is_shown && !is_busy && !is_covered;
            let ask = { let title = title.clone(); move |video: Option<String>| core.ask_for_title(&title, video.as_deref()) };
            let is_right = { let title = title.clone(); move |video: Option<&str>| untracked(|| {
                core.is_at(&title) && video.is_none_or(|video| core.sources.peek_with(|open| open.as_ref().is_some_and(|open| open.video == video)))
            }) };
            // The core answers at once for what it has, and tries again what failed.
            let appears = was_shown.replace(Some(is_shown)) != Some(is_shown) && is_free;
            let changes = last_video.borrow_mut().replace(now.clone()).is_some_and(|last| last != now) && is_free && !is_right(now.as_deref());
            if appears || changes { ask(now.clone()) }
            // Not at once: another page can still be on its way out and ask for its own, and a source that was picked is about
            // to play when its list has gone.
            if last_open.borrow().as_ref() != Some(&(is_free, open.clone())) {
                *last_open.borrow_mut() = Some((is_free, open));
                let (ask, video) = (ask.clone(), video.clone());
                later.start(async move {
                    exec::millis(400).await;
                    let video = video();
                    if is_free && !is_right(video.as_deref()) { ask(video) }
                });
            }
            // What failed without a connection comes in by itself. A new one needs a moment until it carries something.
            if last_back.replace(Some((is_offline, is_free))) != Some((is_offline, is_free)) {
                let (was_offline, video) = (was_offline.clone(), video.clone());
                back.start(async move {
                    if is_offline { return was_offline.set(true) }
                    if !was_offline.get() || !is_free { return }
                    exec::millis(600).await;
                    was_offline.set(false);
                    ask(video());
                });
            }
        }) }
    }
}
