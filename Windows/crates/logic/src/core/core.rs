//! The account, its add-ons, library and titles, as the screens see them. Window's thread only.

use super::core_library::{CoreLibrary, Key};
use super::*;
use crate::anime::AnimeCounts;
use crate::player::PlayerItem;
use pplay_base::dates::Date;
use pplay_base::signal::Effect;
use pplay_base::{Signal, TaskSlot, exec, net, spawn, tr, untracked};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase { Starting, Ready, Failed(String) }

/// A command that made no sense, and why, for the viewer.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused { fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result { to.write_str(&self.0) } }
impl std::error::Error for Refused {}

/// Screens read the signals and send commands. Each signal is one part of a screen, so only what reads the part that changed is
/// built again. What can be large is in an `Arc`: `get()` copies nothing of it.
///
/// There is one in the app, `Core::shared()`. A test makes its own with [`Core::with`].
pub struct Core {
    pub phase: Signal<Phase>,
    /// What went wrong in the background and nobody has read yet, one of each kind. Whoever shows one drops it.
    pub notices: Signal<Vec<CoreNotice>>,

    // Set by CoreLibrary.
    pub account: Signal<Account>,
    /// Whose session the account service ended, to sign in with it again. A sign-out by hand never sets it.
    pub ended_email: Signal<Option<String>>,
    pub sign_in_code: Signal<Option<SignInCode>>,
    pub continue_watching: Signal<Arc<Vec<KeptTitle>>>,
    pub board: Signal<Arc<Vec<BoardRow>>>,
    pub library: Signal<Arc<Library>>,
    pub title: Signal<Option<Arc<Title>>>,
    pub sources: Signal<Option<Arc<Sources>>>,
    pub addons: Signal<Arc<Vec<Addon>>>,
    pub addon_found: Signal<Option<AddonFound>>,
    pub playback: Signal<Option<Arc<Playback>>>,
    pub about: Signal<Arc<Vec<About>>>,
    pub search: Signal<Option<Arc<Search>>>,
    pub discover: Signal<Option<Arc<Discover>>>,
    pub calendar: Signal<Option<Arc<CalendarMonth>>>,
    pub resolved: Signal<Option<Arc<Resolved>>>,
    /// The ids of what the viewer has watched or begun, in the library or not.
    pub seen: Signal<Arc<FxHashSet<String>>>,
    /// The ids of what is in the library.
    pub saved: Signal<Arc<FxHashSet<String>>>,
    /// The ids of the films that the viewer has watched.
    pub watched: Signal<Arc<FxHashSet<String>>>,
    /// The newest in the library that the viewer hasn’t begun.
    pub to_watch: Signal<Arc<Vec<KeptTitle>>>,
    /// The series that goes on where the open one ends. It doesn't say what was watched in it.
    pub following: Signal<Option<Arc<Title>>>,
    pub renewed: Signal<Option<Arc<Renewed>>>,
    pub shop: Signal<Option<Arc<Shop>>>,

    /// There is no connection to the internet.
    pub is_offline: Signal<bool>,

    folder: PathBuf,
    key: Key,
    rust: CoreLibrary,
    refreshed: Cell<Date>,
    synced: Cell<Date>,
    /// When the viewer was last told that nothing can be saved.
    told_not_stored: Cell<Date>,
    /// The tests have a clock of their own.
    pub now: RefCell<Rc<dyn Fn() -> Date>>,
    /// Something didn't come in or go out since the last refresh.
    missed: Cell<bool>,
    /// Who was signed in before.
    last_email: RefCell<Option<String>>,
    asks_again: TaskSlot,
    connection: RefCell<Option<Effect>>,
    starts: Cell<bool>,
}

pplay_base::shared!(Core);

impl Core {
    fn new() -> Core {
        #[cfg(debug_assertions)]
        if let Some(demo) = Demo::core() { return demo }
        Core::with(pplay_base::places::kept().join("Core"), CoreNetwork::live(), || CoreKey::current().map_err(|problem| problem.to_string()))
    }

    /// - `key`: what the files are sealed with. It is asked for on the core's own thread.
    pub fn with(folder: PathBuf, network: CoreNetwork, key: impl Fn() -> Result<Option<Vec<u8>>, String> + Send + Sync + 'static) -> Core {
        Core {
            phase: Signal::new(Phase::Starting),
            notices: Signal::default(),
            account: Signal::default(),
            ended_email: Signal::default(),
            sign_in_code: Signal::default(),
            continue_watching: Signal::default(),
            board: Signal::default(),
            library: Signal::default(),
            title: Signal::default(),
            sources: Signal::default(),
            addons: Signal::default(),
            addon_found: Signal::default(),
            playback: Signal::default(),
            about: Signal::default(),
            search: Signal::default(),
            discover: Signal::default(),
            calendar: Signal::default(),
            resolved: Signal::default(),
            seen: Signal::default(),
            saved: Signal::default(),
            watched: Signal::default(),
            to_watch: Signal::default(),
            following: Signal::default(),
            renewed: Signal::default(),
            shop: Signal::default(),
            is_offline: Signal::new(false),
            folder, key: Arc::new(key), rust: CoreLibrary::new(network), refreshed: Cell::new(Date::DISTANT_PAST), synced: Cell::new(Date::DISTANT_PAST),
            told_not_stored: Cell::new(Date::DISTANT_PAST), now: RefCell::new(Rc::new(Date::now)), missed: Cell::new(false), last_email: RefCell::default(),
            asks_again: TaskSlot::new(), connection: RefCell::default(), starts: Cell::new(false),
        }
    }

    fn time(&self) -> Date { let now = self.now.borrow().clone(); now() }

    /// What the viewer has watched, as it is now.
    pub async fn past(&self) -> Option<WatchedPast> { if self.phase.peek() == Phase::Ready { self.rust.past().await } else { None } }

    /// Every title they have kept or begun, as it is now, the last one first.
    pub async fn known(&self) -> Option<Vec<KeptTitle>> { if self.phase.peek() == Phase::Ready { self.rust.known().await } else { None } }

    // The app's life.

    /// Starts, or tries again after a failure.
    pub fn start(&'static self) {
        if self.starts.get() || self.phase.peek() == Phase::Ready { return }
        self.starts.set(true);
        self.phase.set(Phase::Starting);
        let mut letters = self.rust.start(self.folder.clone(), self.key.clone(), |core, problem| {
            core.starts.set(false);
            let is_ready = problem.is_none();
            core.phase.set(problem.map_or(Phase::Ready, Phase::Failed));
            if !is_ready { return }
            core.refresh();
            core.watch_connection();
        });
        spawn(async move { while let Some(letter) = letters.next().await { letter(self) } });
    }

    /// The app is on screen again: what changed on other devices comes in, but not more than every ten minutes. What was watched there
    /// comes sooner, because the viewer may have come here to go on with it.
    pub fn returned(&'static self) {
        if self.phase.peek() != Phase::Ready { return self.start() }
        let (now, plays) = (self.time(), self.playback.peek_with(Option::is_some));
        let age = now - self.refreshed.get();
        // An add-on that is gone for good shouldn't cost a refresh every time.
        if age > 600.0 && !plays || age > 60.0 && self.needs_refresh() { return self.refresh() }
        if plays || self.is_offline.peek() || now - self.synced.get() <= 15.0 { return }
        self.synced.set(now);
        self.send(CoreCommand::Sync {});
    }

    pub fn refresh(&self) {
        self.refreshed.set(self.time());
        self.synced.set(self.refreshed.get());
        self.missed.set(false);
        self.send(CoreCommand::Refresh {});
    }

    /// For a page that is asked for news: until the answers are here, but not for long, and long enough to be seen.
    /// - `ask`: for what else the page shows.
    pub async fn refresh_and_wait(&self, ask: impl Future<Output = ()>) {
        self.refresh();
        ask.await;
        let least = exec::millis(600);
        if !self.is_offline.peek() { self.save(Duration::from_secs(6)).await; }
        least.await;
    }

    /// Without the account's add-ons nothing plays, so nobody should have to ask for them by hand.
    fn ask_again_for_addons(&'static self) {
        self.asks_again.start(async move {
            for wait in [5.0, 20.0, 60.0] {
                exec::seconds(wait).await;
                if !self.account.peek_with(|account| account.addons_failed) { return }
                // Without a connection it waits for that, and a film shouldn't share it.
                if !self.is_offline.peek() && self.playback.peek_with(Option::is_none) { self.refresh() }
            }
        });
    }

    fn needs_refresh(&self) -> bool {
        let failed = |rows: &[BoardRow]| rows.iter().any(|row| row.state == LoadState::Failed);
        self.missed.get() || self.account.peek_with(|account| account.addons_failed)
            || self.discover.peek_with(|discover| discover.as_ref().is_some_and(|discover| discover.state == LoadState::Failed))
            || self.calendar.peek_with(|month| month.as_ref().is_some_and(|month| month.state == LoadState::Failed))
            || self.board.peek_with(|rows| failed(rows)) || self.search.peek_with(|search| search.as_ref().is_some_and(|search| failed(&search.rows)))
    }

    /// What failed without a connection is tried again as soon as there is one.
    fn watch_connection(&'static self) {
        *self.connection.borrow_mut() = Some(Effect::new(move || {
            let is_offline = net::is_offline();
            untracked(|| {
                let is_back = self.is_offline.peek() && !is_offline;
                self.is_offline.set(is_offline);
                if is_back && self.needs_refresh() { self.refresh() }
            });
        }));
    }

    /// For looking at the pages.
    #[cfg(debug_assertions)]
    pub fn pretend_offline(&self) {
        *self.connection.borrow_mut() = None;
        self.is_offline.set(true);
    }

    /// Waits until the last position is stored and has reached the account. For when the app is left or quit. False if time
    /// ran out first.
    pub fn save(&self, limit: Duration) -> impl Future<Output = bool> + use<> { self.rust.settle(limit) }

    // Commands.

    pub fn send(&self, command: CoreCommand) { self.rust.send(command) }

    /// Waits for the views that change at once, and fails if the command made no sense.
    pub fn run(&self, command: CoreCommand) -> impl Future<Output = Result<(), Refused>> + use<> {
        let answer = self.rust.run(command);
        async move { answer.await.map_or(Ok(()), |problem| Err(Refused(problem))) }
    }

    /// Finds out where a source of the open title comes from, without playing it.
    pub async fn resolve(&self, source: &str) -> Result<Arc<Resolved>, Refused> {
        self.run(CoreCommand::Resolve { source: source.to_owned() }).await?;
        self.resolved
            .peek()
            .filter(|found| found.playback.source == source)
            .ok_or_else(|| Refused(tr!("This source has no address that PPlay can download from.")))
    }

    /// The film that plays, at an address that its add-on gives now. `None` if it has the file no more, or takes too long.
    pub async fn renew(&self, source: &str) -> Option<PlayerItem> {
        self.run(CoreCommand::Renew { source: source.to_owned() }).await.ok()?;
        for _ in 0..200 {
            let renewed = self.renewed.peek().filter(|renewed| renewed.source == source)?;
            if renewed.state != LoadState::Loading { return renewed.playback.as_ref().and_then(PlayerItem::of) }
            exec::millis(100).await;
        }
        None
    }

    pub(super) fn set_account(&'static self, new: Account) {
        if new.state == AccountState::SignedIn { self.ended_email.set(None) }
        let asks = self.account.peek_with(|old| {
            if old.state == AccountState::SignedIn && new.state == AccountState::Guest { *self.last_email.borrow_mut() = old.email.clone() }
            new.addons_failed && !old.addons_failed
        });
        self.account.put(new);
        if asks { self.ask_again_for_addons() }
    }

    pub fn receive(&self, notice: CoreNotice) {
        match notice.kind {
            // Their pages say so themselves, and it is tried again.
            NoticeKind::AddonsNotLoaded | NoticeKind::LibraryNotLoaded | NoticeKind::ProgressNotSent => return self.missed.set(true),
            NoticeKind::AddonsNotSent => self.missed.set(true),
            NoticeKind::NotStored => {
                // On a full device this comes every few seconds while a film plays.
                let now = self.time();
                if now - self.told_not_stored.get() <= 60.0 * 60.0 { return }
                self.told_not_stored.set(now);
            }
            // The account is a guest's by now.
            NoticeKind::SignedOut => self.ended_email.set(self.last_email.borrow().clone()),
            NoticeKind::SignInFailed | NoticeKind::AddonNotChanged | NoticeKind::Other => {}
        }
        self.notices.update(|notices| match notices.iter().position(|one| one.kind == notice.kind) {
            Some(place) => notices[place] = notice,
            None if notice.kind == NoticeKind::NotStored => notices.insert(0, notice),
            None => notices.push(notice),
        });
    }

    pub fn notice(&self, kind: NoticeKind) -> Option<CoreNotice> { self.notices.with(|notices| notices.iter().find(|one| one.kind == kind).cloned()) }

    pub fn drop_notice(&self, kind: NoticeKind) {
        if self.notices.peek_with(|notices| notices.iter().any(|one| one.kind == kind)) {
            self.notices.update(|notices| notices.retain(|one| one.kind != kind))
        }
    }

    pub(super) fn receive_title(&'static self, new: Option<Title>) {
        let Some(new) = new else { return self.title.put(None) };
        let counts = AnimeCounts::shared();
        let new = Arc::new(counts.counted(new));
        self.title.put(Some(new.clone()));
        if new.details.is_none() { return }
        spawn(async move {
            if !counts.learn(&new).await { return }
            let Some(now) = self.title.peek().filter(|now| now.id == new.id) else { return };
            drop(new);
            self.title.put(Some(Arc::new(counts.counted(Arc::unwrap_or_clone(now)))));
        });
    }

    /// Without such an add-on there is only something to read, and nothing offers to play.
    pub fn gives_sources(&self) -> bool { self.addons.with(|addons| addons.iter().any(Addon::has_much_to_play)) }

    /// For tests.
    pub async fn settle(&self) {
        self.save(Duration::from_secs(5)).await;
        // What it changed is on its way to the window's thread.
        self.rust.after_changes().await;
    }

    pub async fn stop(&self) {
        *self.connection.borrow_mut() = None;
        self.rust.stop().await;
    }
}
