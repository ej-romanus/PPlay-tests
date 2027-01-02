//! One film or episode from the moment it was asked for, through every source that is tried, until it is closed.

use super::{Coming, FilmAbout, Manner, TitleRef};
use crate::anime::{AnimeAdvice, AnimeIndex};
use crate::core::{Core, CoreCommand, Details, Episode, FoundSubtitles, LoadState, Refused, Title, Watching};
use crate::core::AccountState;
use crate::downloads::Downloads;
use crate::home::HomeWords;
use crate::player::skips::VideoNumber;
use crate::player::sleep::SleepTimer;
use crate::player::tracks::TrackWishes;
use crate::player::{PlayerItem, PlayerModel, PlayerReport, PlayerSubtitle, SystemPlayback};
use crate::queue::FilmQueue;
use crate::title::{GivenUp, KeptSources, NextUp, Quality, SlowSizes, SourceAim, SourceChoice, SourceChooser, SourceFacts, SourceTaste};
use crate::torrents::TorrentFile;
use pplay_base::{Date, Signal, TaskSlot, clock, exec, tr};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub enum Step {
    /// The add-ons are being asked.
    Asking,
    /// None of them has it, or every source was tried.
    Nothing { tried: usize },
    Playing(Rc<Play>),
}

/// One source of it.
pub struct Play {
    pub id: u64,
    pub item: PlayerItem,
    /// The player that has opened it already.
    pub model: Option<Rc<PlayerModel>>,
    /// How the lists of skip times know it.
    pub number: Option<VideoNumber>,
    pub on_video: Rc<dyn Fn(&TorrentFile)>,
    pub on_progress: Option<Rc<dyn Fn(f64, f64)>>,
    pub on_report: Option<Rc<dyn Fn(PlayerReport)>>,
    /// Asks the add-on for the same file once more.
    pub on_renew: Option<Rc<dyn Fn() -> Renewal>>,
    /// Another source can take its place.
    pub gives_way: Rc<dyn Fn() -> bool>,
    /// It took over from another film or episode in the player.
    pub follows: bool,
    /// Where the viewer had stopped before, for one that starts at its beginning all the same.
    pub passed_over: Option<f64>,
}

pub type Renewal = std::pin::Pin<Box<dyn Future<Output = Option<PlayerItem>>>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub episode: Episode,
    pub place: f64,
    pub queue: Option<Vec<Episode>>,
}

impl Left {
    /// Not one that had hardly begun, or that was as good as over.
    pub fn is_worth(place: f64, length: f64) -> bool { place > 60.0 && place <= length * 0.9 }
}

/// Why the source before is gone, until there is a picture again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change { Left { has_place: bool }, Smaller { has_place: bool }, Dead }

impl Change {
    /// While the next one is looked for.
    pub fn asking(self) -> String {
        match self {
            Change::Left { has_place: true } => tr!("Looking for another source. Your place is kept."),
            Change::Left { has_place: false } => tr!("Looking for another source"),
            Change::Smaller { has_place: true } => tr!("Looking for a smaller source. Your place is kept."),
            Change::Smaller { has_place: false } => tr!("Looking for a smaller source"),
            Change::Dead => tr!("That source didn’t open. Trying the next one."),
        }
    }

    /// While the next one opens.
    pub fn opening(self) -> Option<String> {
        match self {
            Change::Left { has_place } | Change::Smaller { has_place } => has_place.then(|| tr!("Your place is kept.")),
            Change::Dead => Some(tr!("That source didn’t open. This is the next one.")),
        }
    }
}

/// The next season's wishes go along only once it begins.
pub(super) struct Followed { pub title: String, pub by: Option<String> }

pub struct Showing {
    pub id: u64,
    pub(super) me: Weak<Showing>,
    pub step: Signal<Step>,
    pub about: Signal<FilmAbout>,
    /// The film, or the series with the episode that plays.
    pub title: Signal<Option<TitleRef>>,
    /// The series with its episodes, once it is known.
    pub details: Signal<Option<Arc<Details>>>,
    /// The episode after this one, or the first film in the queue when there is none.
    pub next: Signal<Option<Episode>>,
    /// The viewer's queue of films, which goes on from one title to another.
    pub waiting: &'static FilmQueue,
    /// What the viewer put in an order of their own, or `None` for one after the other. An empty one stops after this episode.
    pub queue: Signal<Option<Vec<Episode>>>,
    /// For as long as this is open, nothing starts by itself.
    pub stays_here: Signal<bool>,
    /// How many episodes began by themselves since the viewer last did something.
    pub alone: Cell<i64>,
    /// When that was.
    pub(super) last_touch: Cell<Instant>,
    /// The episode that was left in its middle for this one, maybe by a slip.
    pub left: Signal<Option<Left>>,
    /// When the player began to leave for what plays now, to know how long that takes.
    pub left_at: Cell<Option<Instant>>,
    /// The viewer locked the player's screen, which goes on for the next episode.
    pub is_locked: Cell<bool>,
    pub manner: Cell<Manner>,
    /// The next episode's source, from a while before this one ends.
    pub coming: Signal<Option<Rc<Coming>>>,
    /// What its file is called, as far as the add-on told.
    file: RefCell<Option<String>>,
    /// What add-ons have found for what plays.
    pub(super) found: Signal<FoundSubtitles>,
    /// The viewer's own files and links for it, which every other source gets too.
    pub(super) added: Signal<Vec<PlayerSubtitle>>,
    /// The languages to start with, which every episode shares.
    pub(super) wishes: RefCell<Rc<TrackWishes>>,
    /// The next season, where it is listed as a series of its own.
    pub(super) sequel: RefCell<Option<Arc<Title>>>,
    /// For the title after this one, by its id.
    pub(super) later_wishes: RefCell<Option<(String, Rc<TrackWishes>)>>,
    /// The series whose next season was looked for, and what that is called.
    pub(super) followed: RefCell<Option<Followed>>,
    /// It goes on through every episode.
    pub sleep: Rc<SleepTimer>,
    pub(super) core: Option<&'static Core>,
    pub(super) tried: RefCell<FxHashSet<String>>,
    /// The same by their files, for when an add-on calls one something else the next time.
    given_up: RefCell<GivenUp>,
    /// The source that plays or opens now. `None` for a download.
    pub(super) current: RefCell<Option<SourceChoice>>,
    /// The first one that didn't open, until the viewer has heard of it.
    missed: RefCell<Option<Arc<SourceFacts>>>,
    pub(super) watching: RefCell<Option<Rc<Watching>>>,
    /// Which start counts. One that counts no more closes what it opened.
    starting: Cell<Option<u64>>,
    pub(super) looking: TaskSlot,
    /// How patient the viewer was already, from 0 to 3. The longer it takes, the less will do.
    pub waited: Signal<usize>,
    first_answer: Cell<Option<Instant>>,
    /// For how long the page below had asked already. It counts once.
    pub(super) head_start: Cell<Duration>,
    /// What it asked for advice about.
    advised: RefCell<Vec<String>>,
    /// A download comes before every source, but only once.
    may_use_download: Cell<bool>,
    /// The same for what is made ready.
    pub(super) preparing: Cell<Option<u64>>,
    pub(super) has_genres: Cell<bool>,
    /// The source before came too slowly, so the next one is a smaller one.
    wants_smaller: Cell<bool>,
    /// How large that one was, and the one that plays now, as far as anyone says.
    too_large: Cell<Option<i64>>,
    pub(super) size: Cell<Option<i64>>,
    /// The viewer left a source, so the title stays with what comes instead. One that only didn't open is no reason for that.
    has_left: Cell<bool>,
    /// The viewer picked the source, so nothing takes its place without them.
    is_picked: Cell<bool>,
    /// Another source plays without trouble, as far as one can say beforehand.
    has_spare: Cell<bool>,
    pub change: Signal<Option<Change>>,
    /// How many sources in a row gave way by themselves.
    replaced: Cell<u32>,
    /// Where the next source starts, in place of what the core has kept.
    pub(super) place: Cell<Option<f64>>,
    /// What plays next took over from another film or episode.
    pub(super) follows: Cell<bool>,
    /// How often the core was sent back to this title, after something else was opened there.
    returns: Cell<u32>,
    /// What none of the add-ons has. It waits for the viewer, and a film of the queue lets the next one go first.
    pub lacks_source: Signal<FxHashSet<String>>,
    /// How often looking for the next one's source came to nothing, and when it is tried again.
    pub(super) failures: Cell<usize>,
    pub(super) tries_again: Cell<Option<Instant>>,
    /// The player has closed, and nothing starts here any more.
    pub(super) is_over: Cell<bool>,
    /// The viewer has the list of sources open, which needs the core for what plays now.
    lists_sources: Cell<bool>,
}

pub(super) fn new_id() -> u64 {
    thread_local! { static LAST: Cell<u64> = const { Cell::new(0) }; }
    LAST.set(LAST.get() + 1);
    LAST.get()
}

/// The smaller of what is known.
fn least(one: Option<i64>, other: Option<i64>) -> Option<i64> { [one, other].into_iter().flatten().min() }

impl Showing {
    fn made(step: Step, about: FilmAbout, title: Option<TitleRef>, core: Option<&'static Core>, wishes: Rc<TrackWishes>, waiting: &'static FilmQueue)
        -> Rc<Showing> {
        Rc::new_cyclic(|me| Showing {
            id: new_id(), me: me.clone(), step: Signal::new(step), about: Signal::new(about), title: Signal::new(title), details: Signal::new(None),
            next: Signal::new(None), waiting, queue: Signal::new(None), stays_here: Signal::new(false), alone: Cell::new(0), last_touch: Cell::new(clock::now()),
            left: Signal::new(None), left_at: Cell::new(None), is_locked: Cell::new(false), manner: Cell::default(), coming: Signal::new(None),
            file: RefCell::default(), found: Signal::default(), added: Signal::new(vec![]), wishes: RefCell::new(wishes), sequel: RefCell::default(),
            later_wishes: RefCell::default(), followed: RefCell::default(), sleep: SleepTimer::new(), core, tried: RefCell::default(),
            given_up: RefCell::default(), current: RefCell::default(), missed: RefCell::default(), watching: RefCell::default(), starting: Cell::new(None),
            looking: TaskSlot::new(), waited: Signal::new(0), first_answer: Cell::new(None), head_start: Cell::new(Duration::ZERO),
            advised: RefCell::default(), may_use_download: Cell::new(true), preparing: Cell::new(None), has_genres: Cell::new(false),
            wants_smaller: Cell::new(false), too_large: Cell::new(None), size: Cell::new(None), has_left: Cell::new(false), is_picked: Cell::new(false),
            has_spare: Cell::new(false), change: Signal::new(None), replaced: Cell::new(0), place: Cell::new(None), follows: Cell::new(false),
            returns: Cell::new(0), lacks_source: Signal::default(), failures: Cell::new(0), tries_again: Cell::new(None), is_over: Cell::new(false),
            lists_sources: Cell::new(false),
        })
    }

    /// For what plays without an add-on.
    pub(super) fn link(item: PlayerItem, on_video: Rc<dyn Fn(&TorrentFile)>, on_progress: Rc<dyn Fn(f64, f64)>, waiting: &'static FilmQueue) -> Rc<Showing> {
        let about = FilmAbout { title: item.title.clone(), ..FilmAbout::default() };
        let play = Play {
            id: new_id(), item, model: None, number: None, on_video, on_progress: Some(on_progress), on_report: None, on_renew: None,
            gives_way: Rc::new(|| false), follows: false, passed_over: None,
        };
        Showing::made(Step::Playing(Rc::new(play)), about, None, None, TrackWishes::new(None, false), waiting)
    }

    pub(super) fn new(title: TitleRef, about: FilmAbout, core: &'static Core, wishes: Option<Rc<TrackWishes>>, waiting: &'static FilmQueue) -> Rc<Showing> {
        let wishes = wishes.unwrap_or_else(|| TrackWishes::new(Some(&title.id), title.is_series()));
        let showing = Showing::made(Step::Asking, about, Some(title), Some(core), wishes, waiting);
        showing.learn_language(&[]);
        showing.listen_to_wishes();
        showing
    }

    /// Another source can take over.
    pub fn has_more(&self) -> bool { self.core.is_some() }
    /// How long nobody has touched anything, in seconds.
    pub fn untouched(&self) -> f64 { clock::now().saturating_duration_since(self.last_touch.get()).as_secs_f64() }
    pub fn offers(&self) -> Vec<PlayerSubtitle> { self.added.get().into_iter().chain(self.found.get().subtitles).collect() }
    pub fn found(&self) -> FoundSubtitles { self.found.get() }
    pub fn file(&self) -> Option<String> { self.file.borrow().clone() }
    pub fn given_up(&self) -> GivenUp { self.given_up.borrow().clone() }
    /// What plays now, for a list of sources. `None` for a download.
    pub fn current(&self) -> Option<SourceChoice> { self.current.borrow().clone() }
    pub fn wishes(&self) -> Rc<TrackWishes> { self.wishes.borrow().clone() }
    pub fn lists_sources(&self) -> bool { self.lists_sources.get() }
    pub fn set_lists_sources(&self, on: bool) {
        self.lists_sources.set(on);
        if on && self.coming.peek_with(Option::is_none) { self.stop_preparing() }
    }

    /// What plays goes first. The next one is opened when its turn comes, or a while from now.
    pub fn make_space(&self) {
        if self.coming.peek_with(Option::is_none) && self.preparing.get().is_none() { return }
        crate::player::PlayerLog::note("Memory was short, so the next one was closed");
        self.stop_preparing();
        self.tries_again.set(Some(clock::now() + Duration::from_secs(120)));
    }

    /// The next episode may have opened with what was wished before.
    pub(super) fn listen_to_wishes(&self) {
        let me = self.me.clone();
        self.wishes.borrow().set_on_keep(move || {
            let Some(showing) = me.upgrade() else { return };
            showing.stop_preparing();
            // What goes along to the next season isn't the same any more.
            showing.later_wishes.replace(None);
        });
    }

    // Finding a source

    fn is_asking(&self) -> bool { self.step.peek_with(|step| matches!(step, Step::Asking)) }
    pub(crate) fn is_starting(&self) -> bool { self.starting.get().is_some() }

    pub(super) fn open_in_core(core: &Core, title: &TitleRef) {
        core.send(CoreCommand::OpenTitle { r#type: title.r#type.clone(), id: title.id.clone(), video: title.video.clone() })
    }

    pub(super) fn ask(&self) {
        let (Some(core), Some(title)) = (self.core, self.title.peek()) else { return };
        self.step.put(Step::Asking);
        self.returns.set(0);
        if self.plays_download(None) { return }
        Showing::open_in_core(core, &title);
    }

    /// Asks every add-on again, and forgets what was tried.
    pub fn ask_again(&self) {
        self.forget();
        if let Some(core) = self.core {
            core.refresh();
            // The core keeps its answers for as long as the title is open.
            core.send(CoreCommand::CloseTitle {});
        }
        self.ask();
    }

    /// Call this whenever the core's title, sources or account change, for as long as the step is `Asking`.
    pub fn look(&self) { pplay_base::untracked(|| self.look_now()) }

    fn look_now(&self) {
        let (Some(core), Some(mut title)) = (self.core, self.title.peek()) else { return };
        if !self.is_asking() || self.is_starting() || !core.is_at(&title) { return }
        let open = core.title.peek();
        let state = open.as_ref().map(|open| open.state);
        let details = open.as_ref().and_then(|open| open.details.as_ref());
        if let Some(details) = details {
            self.learn();
            self.dress(details);
            if title.video.is_none() && let Some(next) = NextUp::of(details) {
                title.video = Some(next.id.clone());
                self.about.update(|about| about.detail = next.label());
                if !self.aims_at(&title) { return }
            }
            // The core would wait for every add-on with details before it finds this out.
            if title.video.is_none() && let Some(video) = &details.default_video {
                title.video = Some(video.clone());
                if !self.aims_at(&title) { return }
            }
        } else if title.video.is_none() && matches!(state, Some(LoadState::Failed | LoadState::Empty)) {
            // Nobody can say which episode comes next, but a film may have sources all the same.
            if title.is_series() { return self.give_up() }
            title.video = Some(title.id.clone());
            if !self.aims_at(&title) { return }
        }
        // A series has no sources until it is known which episode comes next.
        if title.is_series() && title.video.is_none() && core.title.peek().is_some_and(|open| open.state == LoadState::Loading) { return }
        let Some(sources) = core.sources_of(&title, title.video.as_deref()) else { return };
        self.looking.cancel();
        self.seek_advice(&title, core);
        let aim = if self.wants_smaller.get() && self.too_large.get().is_none() { SourceAim::Compatibility } else { SourceAim::saved() };
        let open = core.title.peek();
        let mut taste = SourceTaste::saved(&title, None, aim, open.as_ref().and_then(|open| open.details.as_ref()));
        taste.too_large = least(self.too_large.get(), taste.too_large);
        taste.given_up = self.given_up();
        let (me, tried) = (self.me.clone(), self.tried.borrow().clone());
        self.looking.start(async move {
            let ranked = SourceChooser::ranked_away(sources.clone(), taste.clone(), tried).await;
            let Some(showing) = me.upgrade().filter(|showing| showing.is_asking() && !showing.is_starting()) else { return };
            let Some(best) = ranked.into_iter().next() else {
                // Signing in brings the account's add-ons, and those haven't been asked yet.
                if core.account.peek_with(|account| account.state != AccountState::SigningIn) && SourceChooser::has_answered(&sources) { showing.give_up() }
                return;
            };
            if SourceChooser::is_settled(&sources, &best, &taste) { return showing.start(&best, false, true, None) }
            let answered = showing.first_answer.get().unwrap_or_else(clock::now);
            showing.first_answer.set(Some(answered));
            if !SourceChooser::may_start(&best, showing.waited.peek(), &taste) { return }
            drop(showing);
            // Where nothing came for long, the first answer is seldom the only one of that moment.
            exec::sleep_until(answered + Duration::from_millis(600)).await;
            let Some(showing) = me.upgrade().filter(|showing| showing.is_asking() && !showing.is_starting()) else { return };
            showing.start(&best, false, true, None);
        });
    }

    fn give_up(&self) {
        self.step.put(Step::Nothing { tried: self.tried.borrow().len() });
        SystemPlayback::let_go();
    }

    pub(super) fn dress(&self, details: &Details) {
        let (art, logo) = self.about.peek_with(|about| (about.art.is_none(), about.logo.is_none()));
        if art && details.background.is_some() { self.about.update(|about| about.art = details.background.clone()) }
        if logo && details.logo.is_some() { self.about.update(|about| about.logo = details.logo.clone()) }
    }

    /// Which copies of an anime are the best. The film doesn't wait for it.
    fn seek_advice(&self, title: &TitleRef, core: &'static Core) {
        let (video, genres) = (title.played_id().to_owned(), core.genres_of(title));
        let asks: Vec<String> = std::iter::once(video.clone()).chain(genres.iter().cloned()).collect();
        if *self.advised.borrow() == asks { return }
        self.advised.replace(asks);
        let me = self.me.clone();
        exec::spawn(async move {
            if AnimeAdvice::shared().ask(&video, &genres).await && let Some(showing) = me.upgrade() { showing.look() }
        });
    }

    /// Now it is known what to ask for. False if there is nothing to read yet.
    fn aims_at(&self, title: &TitleRef) -> bool {
        self.title.set(Some(title.clone()));
        // The core often guessed the same, and then it has nothing new to say when it is asked again.
        if self.core.is_some_and(|core| core.sources_of(title, title.video.as_deref()).is_some()) && !self.plays_download(None) { return true }
        if !self.is_starting() { self.ask() }
        false
    }

    /// Slow add-ons get the first of these. After that the best source so far plays, if it is a good one. After the second any that plays
    /// without trouble will do, and after the third a heavy one too.
    pub const WAITS: [Duration; 3] = [Duration::from_millis(2500), Duration::from_secs(5), Duration::from_secs(8)];

    pub fn take_head_start(&self) -> Duration { self.head_start.take() }

    pub fn has_waited(&self, level: usize) {
        self.waited.set(self.waited.peek().max(level));
        // The core was asked for something else meanwhile, and nothing would ever come in.
        if self.is_asking() && !self.is_starting() && self.returns.get() < 2
            && let (Some(core), Some(title)) = (self.core, self.title.peek().filter(|title| title.video.is_some()))
            && (pplay_base::untracked(|| !core.is_at(&title))
                || core.sources.peek_with(|sources| sources.as_ref().is_some_and(|sources| Some(&sources.video) != title.video.as_ref()))) {
            self.returns.set(self.returns.get() + 1);
            Showing::open_in_core(core, &title);
        }
        self.look();
    }

    // Playing

    /// - `ahead`: the same source, if it is open already.
    pub fn start(&self, choice: &SourceChoice, is_picked: bool, keeps: bool, ahead: Option<Coming>) {
        let Some(core) = self.core else { return };
        let (title, now) = (self.title.peek(), Date::now());
        if let Some(title) = &title {
            // After one that the viewer didn't want, the title stays with the next one too. After one that didn't open, only today
            // and only this film or episode: the next one's best source is most likely fine. And a slow connection is no reason to
            // see a small file tomorrow.
            if is_picked {
                if keeps { KeptSources::set(&title.id, true) } else { KeptSources::free(&title.id, title.played_id()) }
                if let Some(slow) = SlowSizes::of(&title.id, now) && choice.facts.size.unwrap_or(0) >= slow { SlowSizes::set(&title.id, None, now) }
            } else if self.wants_smaller.get() {
                KeptSources::set(&title.id, false);
                KeptSources::set_lately(title.played_id(), now);
                if let Some(too_large) = self.too_large.get() { SlowSizes::set(&title.id, Some(too_large), now) }
            } else if self.has_left.get() { KeptSources::set(&title.id, true)
            } else if !self.tried.borrow().is_empty() { KeptSources::set_lately(title.played_id(), now)
            } else if core.sources.peek_with(|sources| sources.as_ref().and_then(|sources| sources.last.as_deref()) != Some(choice.id())) {
                KeptSources::set(&title.id, false)
            }
        }
        self.is_picked.set(is_picked);
        self.current.replace(Some(choice.clone()));
        self.size.set(choice.facts.size);
        self.tried.borrow_mut().insert(choice.id().to_owned());
        self.about.update(|about| about.source = Some(choice.summary()));
        self.file.replace(choice.source.file.clone());
        self.may_use_download.set(false);
        if let Some(title) = &title && let Some(open) = pplay_base::untracked(|| core.open_title(title)) && let Some(details) = &open.details { self.dress(details) }
        let place = self.place.get();
        if let Some(ahead) = ahead && let Some(resolved) = ahead.source.as_ref().map(|source| source.1.clone()) {
            return self.begin(Some(ahead), move || { let resolved = resolved.clone(); async move { Watching::start_resolved(&resolved, place, core).await } });
        }
        let source = choice.source.clone();
        self.begin(None, move || { let source = source.clone(); async move { Watching::start(&source, place, core).await } })
    }

    /// Plays it from the device, if it is there.
    /// - `ahead`: with the player that may have opened it already.
    pub(super) fn plays_download(&self, ahead: Option<&Coming>) -> bool {
        if !self.may_use_download.get() || self.is_starting() { return false }
        let (Some(core), Some(title)) = (self.core, self.title.peek()) else { return false };
        let downloads = Downloads::shared();
        let Some(download) = pplay_base::untracked(|| downloads.finished(&title)) else { return false };
        self.may_use_download.set(false);
        self.current.replace(None);
        // The page that it was opened from may still be there to ask.
        if download.countries.is_none() { self.learn() }
        // It starts in the same language as the stream does, also without a connection.
        if let Some(countries) = download.countries.as_ref().filter(|countries| !countries.is_empty()) { self.wishes().learn_countries(countries) }
        if let Some(genres) = download.genres.as_ref().filter(|genres| !genres.is_empty()) { self.learn_language(genres) }
        self.about.update(|about| {
            about.source = Some(tr!("Downloaded"));
            if about.detail.is_none() { about.detail = download.about.detail.clone() }
            if about.art.is_none() { about.art = download.about.art.clone() }
        });
        self.file.replace(download.origin.file.clone());
        // Another one would need a connection.
        self.is_picked.set(true);
        let place = self.place.get();
        self.begin(ahead.cloned(), move || {
            let download = download.clone();
            async move {
                Watching::start_download(downloads.ear(download.id), downloads.item(&download), &download.origin.source, &download.origin.saved, place, core).await
            }
        });
        true
    }

    /// - `coming`: with a player that may have opened it already.
    pub(super) fn begin<Started>(&self, coming: Option<Coming>, start: impl Fn() -> Started + 'static)
    where Started: Future<Output = Result<Option<Rc<Watching>>, Refused>> + 'static {
        let (me, round) = (self.me.clone(), new_id());
        self.starting.set(Some(round));
        exec::spawn(async move {
            let close_coming = |coming: &Option<Coming>| if let Some(model) = coming.as_ref().and_then(|coming| coming.model.as_ref()) { model.close() };
            // Whoever cancels it has closed what played, so this one closes what it has begun.
            let counts = || me.upgrade().filter(|showing| showing.starting.get() == Some(round));
            let started = loop {
                if counts().is_none() { return close_coming(&coming) }
                match start().await {
                    // The film before this one was closed while it still started.
                    Ok(None) => exec::millis(50).await,
                    Ok(Some(watching)) => break Ok(watching),
                    Err(problem) => break Err(problem),
                }
            };
            let Some(showing) = counts() else {
                close_coming(&coming);
                if let Ok(watching) = started { watching.close() }
                return;
            };
            showing.starting.set(None);
            match started {
                Ok(watching) => showing.plays(watching, coming),
                Err(_) => {
                    close_coming(&coming);
                    showing.did_not_open();
                    showing.play_next_source();
                }
            }
        });
    }

    fn plays(&self, watching: Rc<Watching>, coming: Option<Coming>) {
        self.watching.replace(Some(watching.clone()));
        // Until here it stays in the queue, because it may have no source.
        if let Some(title) = self.title.peek() { self.waiting.remove(&title.id) }
        self.found.put(FoundSubtitles::default());
        // It can have a place in it by now, or another address.
        let model = coming.and_then(|coming| coming.model).filter(|model| {
            let fits = model.item.peek_with(|item| *item == watching.item);
            if !fits { model.close() }
            fits
        });
        let starts_afresh = self.place.take() == Some(0.0);
        let (core, me) = (self.core, self.me.clone());
        let (videos, reports, renews) = (watching.clone(), watching.clone(), watching.source.clone());
        self.step.put(Step::Playing(Rc::new(Play {
            id: new_id(), item: watching.item.clone(), model, number: self.number(),
            on_video: Rc::new(move |video| videos.plays(video)),
            on_progress: None,
            on_report: Some(Rc::new(move |report| reports.report(report))),
            on_renew: Some(Rc::new(move || {
                let source = renews.clone();
                Box::pin(async move { core?.renew(&source).await })
            })),
            gives_way: Rc::new(move || me.upgrade().is_some_and(|showing| showing.may_give_way())),
            follows: self.follows.get(),
            passed_over: starts_afresh.then_some(watching.kept),
        })));
    }

    fn number(&self) -> Option<VideoNumber> {
        let title = self.title.peek()?;
        let open = pplay_base::untracked(|| self.core?.open_title(&title));
        let videos = open.as_ref().and_then(|open| open.details.as_ref()).map_or(&[][..], |details| &details.videos);
        VideoNumber::among(&title, title.video.as_deref(), videos)
    }

    /// How many sources there are for what plays, if the core still has them.
    pub fn source_count(&self) -> Option<usize> {
        use crate::core::SourceKind::{Link, Torrent};
        let title = self.title.get()?;
        let sources = self.core?.sources_of(&title, title.video.as_deref())?;
        Some(sources.groups.iter().flat_map(|group| &group.items).filter(|source| matches!(source.kind, Link | Torrent)).count())
    }

    /// The viewer leaves this source, or had it left as soon as it stalls. The next best one takes over at the same place.
    pub fn play_another(&self, is_smaller: bool, has_place: bool) {
        self.change.set(Some(if is_smaller { Change::Smaller { has_place } } else { Change::Left { has_place } }));
        if is_smaller {
            self.wants_smaller.set(true);
            self.too_large.set(least(self.too_large.get(), self.size.get()));
        } else { self.has_left.set(true) }
        if let Some(current) = &*self.current.borrow() { self.given_up.borrow_mut().was_left(current) }
        self.play_next_source();
    }

    fn play_next_source(&self) {
        let was_playing = self.step.peek_with(|step| matches!(step, Step::Playing(_)));
        SystemPlayback::expect_more();
        self.let_go();
        self.step.put(Step::Asking);
        let (Some(core), Some(title)) = (self.core, self.title.peek()) else { return };
        // Near its end the core is at the next episode, and has to be asked for this one again.
        if pplay_base::untracked(|| core.sources_of(&title, title.video.as_deref())).is_some() {
            // The add-ons had their time.
            self.waited.set(self.waited.peek().max(2));
            if self.first_answer.get().is_none() { self.first_answer.set(clock::now().checked_sub(Duration::from_secs(1))) }
            return self.look();
        }
        // They are asked from the beginning. A new opening screen counts the time again, and one that was there already doesn't.
        self.waited.set(if was_playing { 0 } else { 2 });
        self.first_answer.set(None);
        if self.coming.peek_with(Option::is_none) { self.stop_preparing() }
        self.ask();
    }

    /// Closes the source that plays. The next one starts exactly where it was.
    fn let_go(&self) {
        let watching = self.watching.take();
        if let Some(reached) = watching.as_ref().and_then(|watching| watching.reached()) { self.place.set(Some(reached)) }
        self.follows.set(false);
        self.lists_sources.set(false);
        if let Some(watching) = watching { watching.close() }
    }

    /// Only a file counts, not a connection that is gone.
    fn did_not_open(&self) {
        let Some(current) = self.current().filter(|_| self.core.is_none_or(|core| !core.is_offline.peek())) else { return };
        self.given_up.borrow_mut().died(&current);
        self.missed.borrow_mut().get_or_insert_with(|| current.facts.clone());
    }

    /// The viewer picked another source for what plays. Everything else stays as it is.
    pub(super) fn change_to(&self, choice: &SourceChoice, is_picked: bool) {
        if self.coming.peek_with(Option::is_none) { self.stop_preparing() }
        self.looking.cancel();
        self.starting.set(None);
        self.change.set(None);
        SystemPlayback::expect_more();
        self.let_go();
        self.waited.set(0);
        self.first_answer.set(None);
        self.missed.replace(None);
        self.wants_smaller.set(false);
        self.too_large.set(None);
        self.replaced.set(0);
        self.step.put(Step::Asking);
        self.start(choice, is_picked, true, None);
    }

    /// The source never showed anything. The next best one takes its place, unless the viewer has to decide. Returns false if they have to.
    pub fn replace_dead(&self) -> bool {
        if self.core.is_none_or(|core| core.is_offline.peek()) { return false }
        // The same file from another add-on doesn't count as another one.
        let files = self.given_up.borrow().dead();
        self.did_not_open();
        if self.is_picked.get() || files >= 3 || self.replaced.get() >= 5 { return false }
        self.replaced.set(self.replaced.get() + 1);
        self.change.set(Some(Change::Dead));
        self.play_next_source();
        true
    }

    /// Only for one that nobody picked, and while there is another that plays without trouble.
    fn may_give_way(&self) -> bool {
        self.has_spare.get() && !self.is_picked.get() && self.current.borrow().is_some() && self.replaced.get() < 3
            && self.core.is_some_and(|core| !core.is_offline.peek())
    }

    /// Looks whether there is one. Call it whenever the core's sources change while a film plays.
    pub async fn look_for_spare(self: Rc<Self>) {
        let found = pplay_base::untracked(|| {
            let (core, title) = (self.core?, self.title.peek()?);
            if self.current.borrow().is_none() { return None }
            let sources = core.sources_of(&title, title.video.as_deref())?;
            let open = core.open_title(&title);
            let mut taste = SourceTaste::saved(&title, None, SourceAim::saved(), open.as_ref().and_then(|open| open.details.as_ref()));
            taste.given_up = self.given_up();
            Some((sources, taste))
        });
        let Some((sources, taste)) = found else { return self.has_spare.set(false) };
        let tried = self.tried.borrow().clone();
        let next = SourceChooser::ranked_away(sources, taste, tried).await;
        self.has_spare.set(next.first().is_some_and(SourceChooser::is_easy));
    }

    /// "The 4K source didn’t open. This one is 1080p." Ask once there is a picture. It is only said once.
    pub fn take_excuse(&self) -> Option<String> {
        let missed = self.missed.take()?;
        let now = self.current()?.facts;
        if now.quality == Quality::Unknown || now.quality >= missed.quality { return None }
        Some(tr!("The %@ source didn’t open. This one is %@.", missed.quality_name, now.quality_name))
    }

    /// How long the film should be, in seconds. `None` for an episode, whose catalogue only says what is usual, and for what the
    /// viewer picked by hand.
    pub fn expected_length(&self) -> Option<f64> {
        if self.is_picked.get() { return None }
        let title = self.title.peek().filter(|title| title.r#type == "movie")?;
        let open = self.core.and_then(|core| pplay_base::untracked(|| core.open_title(&title)));
        let own = self.details.peek();
        let details = open.as_ref().and_then(|open| open.details.as_ref()).or(own.as_deref())?;
        HomeWords::minutes(details.runtime.as_deref()?).map(|minutes| minutes as f64 * 60.0)
    }

    /// Starts over with what is known about sources.
    pub(super) fn forget(&self) {
        self.tried.borrow_mut().clear();
        self.given_up.take();
        self.current.take();
        self.missed.take();
        self.waited.set(0);
        self.first_answer.set(None);
        self.head_start.set(Duration::ZERO);
        self.may_use_download.set(true);
        self.is_picked.set(false);
        self.replaced.set(0);
        self.wants_smaller.set(false);
        self.too_large.set(None);
        self.size.set(None);
        self.has_left.set(false);
        self.place.set(None);
        self.follows.set(false);
        self.lists_sources.set(false);
        self.change.set(None);
    }

    pub(super) fn end(&self) {
        self.is_over.set(true);
        SystemPlayback::let_go();
        self.sleep.set(None);
        self.stop_preparing();
        self.looking.cancel();
        self.starting.set(None);
        let watching = self.watching.take();
        if let Some(watching) = watching { watching.close() }
        if self.followed.borrow().as_ref().is_some_and(|followed| followed.by.is_some()) && let Some(core) = self.core {
            core.send(CoreCommand::Follow { r#type: String::new(), id: None })
        }
    }

    /// Anime starts in Japanese, so it has to be known what is anime.
    pub(super) fn learn_language(&self, genres: &[String]) {
        let Some(title) = self.title.peek().filter(|_| !self.has_genres.get()) else { return };
        self.has_genres.set(!genres.is_empty());
        let (video, genres) = (title.played_id().to_owned(), genres.iter().map(|genre| genre.to_lowercase()).collect::<Vec<_>>());
        let has = |name: &str| genres.iter().any(|genre| genre == name);
        let (wishes, is_called_anime) = (self.wishes(), has("anime"));
        wishes.learn((title.r#type == "anime" || is_called_anime).then_some(true), (!genres.is_empty()).then(|| has("animation")));
        exec::spawn(async move {
            let index = AnimeIndex::shared();
            let is_anime = index.is_anime(&video, &genres).await;
            // Without genres a "no" only says that nobody was asked.
            if is_anime || !genres.is_empty() && !is_called_anime { wishes.learn(Some(is_anime), None) }
            if wishes.now().imdb.is_none()
                && let Some(imdb) = index.entries(&video, &genres).await.and_then(|entries| entries.into_iter().find_map(|entry| entry.imdb)) {
                wishes.learn_imdb(&imdb)
            }
        });
    }
}
