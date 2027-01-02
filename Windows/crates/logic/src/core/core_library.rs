//! Runs the account core on a thread of its own. `Core` is what the screens use.

use super::core_network::{CoreNetwork, CoreRequest};
use super::{AccountState, Core, CoreCommand, CoreNotice, KeptTitle, WatchedPast, address};
use pplay_base::exec::{Receiver, Sender};
use pplay_base::channel;
use pplay_core::{Core as Stremio, Listener, Notice, Request, Response, View};
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Something for the window's thread, such as a view that was read.
pub(super) type Letter = Box<dyn FnOnce(&'static Core) + Send>;
type Job = Box<dyn FnOnce(&mut Desk) + Send>;
/// What the core's files are sealed with. `None` leaves them open.
pub(super) type Key = Arc<dyn Fn() -> Result<Option<Vec<u8>>, String> + Send + Sync>;

/// The core says which views may have changed. They are read and decoded on its thread, away from the window's, and a view that
/// turns out the same goes no further.
#[derive(Clone)]
pub(super) struct CoreLibrary { jobs: mpsc::Sender<Job> }

/// Everything that only the core's thread touches.
struct Desk {
    ear: Ear,
    /// The one that runs, once it does.
    stremio: Option<Arc<Stremio>>,
    /// The last JSON of each view.
    known: [Vec<u8>; VIEWS.len()],
    /// Those that couldn't be read, and are in the log.
    unread: u32,
    has_account: bool,
    /// To the window's thread.
    letters: Option<Sender<Letter>>,
}

/// What the core calls, from any thread. It hands everything on and returns at once.
#[derive(Clone)]
struct Ear { changed: Arc<AtomicU32>, jobs: mpsc::Sender<Job>, network: CoreNetwork }

/// The views that the core announces. The others are read when somebody wants them.
const VIEWS: [View; 22] = {
    let (mut views, mut at) = ([View::Account; 22], 0);
    while at < views.len() { views[at] = View::ALL[at]; at += 1 }
    views
};

impl CoreLibrary {
    pub fn new(network: CoreNetwork) -> CoreLibrary {
        let (jobs, work) = mpsc::channel::<Job>();
        let ear = Ear { changed: Arc::default(), jobs: jobs.clone(), network };
        let run = move || {
            let mut desk = Desk { ear, stremio: None, known: Default::default(), unread: 0, has_account: false, letters: None };
            // For as long as the app runs.
            for job in work { pplay_base::exec::safely("the account", || job(&mut desk)); }
        };
        if let Err(problem) = std::thread::Builder::new().name("core".into()).spawn(run) { log::error!("Core: no thread for it, {problem}") }
        CoreLibrary { jobs }
    }

    fn queue(&self, job: impl FnOnce(&mut Desk) + Send + 'static) { let _ = self.jobs.send(Box::new(job)); }

    /// Starts with what is in the folder.
    /// - `done` hears why it couldn't, after the first views.
    pub fn start(&self, folder: PathBuf, key: Key, done: impl FnOnce(&'static Core, Option<String>) + Send + 'static) -> Receiver<Letter> {
        let (letters, arrive) = channel();
        self.queue(move |desk| {
            desk.letters = Some(letters);
            let started = prepare(&folder).and_then(|()| key()).and_then(|key| {
                let key = key.map(|key| key.try_into().map_err(|_| "The key has another length".to_owned())).transpose()?;
                Stremio::start(&folder, key, Box::new(desk.ear.clone()))
            });
            let problem = match started {
                Ok(stremio) => {
                    desk.stremio = Some(stremio);
                    desk.ear.changed.store(VIEWS.iter().fold(0, |bits, view| bits | view.bit()), Ordering::Release);
                    desk.publish();
                    None
                }
                Err(problem) => Some(problem),
            };
            desk.hand(move |core| done(core, problem));
        });
        arrive
    }

    pub fn send(&self, command: CoreCommand) {
        self.queue(move |desk| {
            let _ = desk.run(command);
            desk.publish();
        });
    }

    /// Runs a command. By the time it is done the views it changed at once are there too. It gives back why the command made no
    /// sense, such as a source that is no longer on screen.
    pub fn run(&self, command: CoreCommand) -> impl Future<Output = Option<String>> + use<> {
        self.ask(move |desk, answer| {
            let problem = desk.run(command).err();
            desk.publish();
            desk.hand(move |_| answer.send(problem));
        }, || Some(STOPPED.to_owned()))
    }

    /// Waits until everything is saved and sent, on another thread than the core's so commands still run.
    pub fn settle(&self, limit: Duration) -> impl Future<Output = bool> + use<> {
        // After the commands that were sent before this.
        self.ask(move |desk, answer| {
            let Some(stremio) = desk.stremio.clone() else { return answer.send(true) };
            let _ = std::thread::Builder::new().name("core settles".into()).spawn(move || answer.send(stremio.settle(limit)));
        }, || false)
    }

    /// For tests: once every change so far has been handed over.
    pub fn after_changes(&self) -> impl Future<Output = ()> + use<> {
        self.ask(|desk, answer| {
            desk.publish();
            desk.hand(move |_| answer.send(()));
        }, || ())
    }

    /// For tests. Nothing calls this once it is over.
    pub fn stop(&self) -> impl Future<Output = ()> + use<> {
        self.ask(|desk, answer| {
            desk.stremio = None;
            Stremio::stop(Duration::from_secs(5));
            answer.send(());
        }, || ())
    }

    /// What the viewer has watched, as it is now.
    pub fn past(&self) -> impl Future<Output = Option<WatchedPast>> + use<> { self.read(View::Past) }

    /// Every title they have kept or begun, as it is now.
    pub fn known(&self) -> impl Future<Output = Option<Vec<KeptTitle>>> + use<> { self.read(View::Known) }

    /// One of the views that the core never says have changed. `None` from a core that has stopped.
    fn read<T: DeserializeOwned + Send + 'static>(&self, view: View) -> impl Future<Output = Option<T>> + use<T> {
        self.ask(move |desk, answer| answer.send(desk.stremio.as_ref().and_then(|stremio| serde_json::from_slice(&stremio.view(view)).ok())), || None)
    }

    /// - `lost` is for when nobody answers any more.
    fn ask<T: Send + 'static, J: FnOnce(&mut Desk, Sender<T>) + Send + 'static>(&self, job: J, lost: fn() -> T) -> impl Future<Output = T> + use<T, J> {
        let (answer, mut answers) = channel();
        self.queue(move |desk| job(desk, answer));
        async move { answers.next().await.unwrap_or_else(lost) }
    }
}

const STOPPED: &str = "The core isn't running";

/// The account's login is in this folder. It is in the viewer's own part of the disk, which others can't read.
fn prepare(folder: &Path) -> Result<(), String> {
    let mut maker = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut maker, 0o700);
    maker.recursive(true).create(folder).map_err(|problem| problem.to_string())
}

// What the core tells.
impl Listener for Ear {
    /// Changes often come in bursts, and are then read once.
    fn changed(&self, views: u32) {
        if self.changed.fetch_or(views, Ordering::AcqRel) == 0 { let _ = self.jobs.send(Box::new(Desk::publish)); }
    }

    fn notice(&self, notice: &Notice) {
        let notice = CoreNotice::from(notice);
        let _ = self.jobs.send(Box::new(move |desk| {
            // After the views that belong to it.
            desk.publish();
            desk.hand(move |core| core.receive(notice));
        }));
    }

    fn fetch(&self, number: u64, asked: &Request) {
        let answer = move |found: Result<(u16, Vec<u8>), String>| {
            if let Some(stremio) = Stremio::running() { stremio.answer(number, found.map(|(status, body)| Response { status, body })) }
        };
        let Some(url) = address(&asked.url) else {
            // The core waits for its own call to return.
            let _ = self.jobs.send(Box::new(move |_| answer(Err("bad URL".to_owned()))));
            return;
        };
        let mut headers = asked.headers.clone();
        if !asked.body.is_empty() {
            headers.retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
            headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        self.network.send(CoreRequest { url, method: asked.method.clone(), headers, body: asked.body.clone() }, Box::new(answer));
    }
}

// Views.
impl Desk {
    fn run(&self, command: CoreCommand) -> Result<(), String> { self.stremio.as_ref().ok_or(STOPPED)?.send(command) }

    fn hand(&self, letter: impl FnOnce(&'static Core) + Send + 'static) {
        if let Some(letters) = &self.letters { letters.send(Box::new(letter)) }
    }

    fn publish(&mut self) {
        let views = self.ear.changed.swap(0, Ordering::AcqRel);
        if views == 0 { return }
        let changes: Vec<Letter> = VIEWS.into_iter().filter(|view| views & view.bit() != 0).filter_map(|view| self.look(view)).collect();
        if !changes.is_empty() { self.hand(move |core| for change in changes { change(core) }) }
    }

    fn look(&mut self, view: View) -> Option<Letter> {
        let json = self.stremio.as_ref()?.view(view);
        let known = &mut self.known[view as usize];
        if json.is_empty() || json == *known { return None }
        let read = match view {
            View::Account => change(&json, |core, value| core.set_account(value)).inspect(|_| self.forget(&json)),
            View::SignInCode => change(&json, |core, value| core.sign_in_code.put(value)),
            View::ContinueWatching => change(&json, |core, value| core.continue_watching.put(Arc::new(value))),
            View::Board => change(&json, |core, value| core.board.put(Arc::new(value))),
            View::Library => change(&json, |core, value| core.library.put(Arc::new(value))),
            View::Title => change(&json, |core, value| core.receive_title(value)),
            View::Sources => change(&json, |core, value: Option<_>| core.sources.put(value.map(Arc::new))),
            View::Addons => change(&json, |core, value| core.addons.put(Arc::new(value))),
            View::AddonFound => change(&json, |core, value| core.addon_found.put(value)),
            View::Playback => change(&json, |core, value: Option<_>| core.playback.put(value.map(Arc::new))),
            View::About => change(&json, |core, value| core.about.put(Arc::new(value))),
            View::Search => change(&json, |core, value: Option<_>| core.search.put(value.map(Arc::new))),
            View::Discover => change(&json, |core, value: Option<_>| core.discover.put(value.map(Arc::new))),
            View::Calendar => change(&json, |core, value: Option<_>| core.calendar.put(value.map(Arc::new))),
            View::Resolved => change(&json, |core, value: Option<_>| core.resolved.put(value.map(Arc::new))),
            View::Seen => change(&json, |core, value| core.seen.put(Arc::new(value))),
            View::Following => change(&json, |core, value: Option<_>| core.following.put(value.map(Arc::new))),
            View::Renewed => change(&json, |core, value: Option<_>| core.renewed.put(value.map(Arc::new))),
            View::Shop => change(&json, |core, value: Option<_>| core.shop.put(value.map(Arc::new))),
            View::Saved => change(&json, |core, value| core.saved.put(Arc::new(value))),
            View::Watched => change(&json, |core, value| core.watched.put(Arc::new(value))),
            View::ToWatch => change(&json, |core, value| core.to_watch.put(Arc::new(value))),
            View::Past | View::Known => return None,
        };
        let known = &mut self.known[view as usize];
        match read {
            Ok(change) => { *known = json; Some(change) }
            Err(place) => {
                // Only when these structs and the core disagree, which the tests look for. The page stays as it is, so the log has to say it.
                known.clear();
                if self.unread & view.bit() == 0 { log::error!("Core: {view:?} can't be read, {place}") }
                self.unread |= view.bit();
                None
            }
        }
    }

    /// Drops what was asked for an account that is gone. Also when it was the account service that ended the session.
    fn forget(&mut self, json: &[u8]) {
        #[derive(serde::Deserialize)]
        struct Only { state: AccountState }
        match serde_json::from_slice(json).map(|only: Only| only.state) {
            Ok(AccountState::SignedIn) => self.has_account = true,
            Ok(AccountState::Guest) => if std::mem::take(&mut self.has_account) { self.ear.network.forget() },
            Ok(AccountState::SigningIn) | Err(_) => {}
        }
    }
}

fn change<T: DeserializeOwned + Send + 'static>(json: &[u8], set: fn(&'static Core, T)) -> Result<Letter, String> {
    match serde_json::from_slice::<T>(json) {
        Ok(value) => Ok(Box::new(move |core| set(core, value))),
        Err(_) => Err(place_of_error::<T>(json)),
    }
}

/// Where something is that can't be read, without what stands there, which is the viewer's own: "no i64 at 0.items.1.length".
pub fn place_of_error<T: DeserializeOwned>(json: &[u8]) -> String {
    let problem = match serde_path_to_error::deserialize::<_, T>(&mut serde_json::Deserializer::from_slice(json)) {
        Ok(_) => return "nothing wrong".to_owned(),
        Err(problem) => problem,
    };
    let said = problem.inner().to_string();
    // What was expected and what is missing are the app's own words. What was found isn't.
    let what = if let Some(name) = said.strip_prefix("missing field `").and_then(|rest| rest.split('`').next()) {
        format!("no {name}")
    } else if let Some((_, kind)) = said.rsplit_once("expected ").filter(|_| problem.inner().is_data()) {
        format!("no {}", kind.split(" at line ").next().unwrap_or_default())
    } else {
        "damaged".to_owned()
    };
    let path = problem
        .path()
        .iter()
        .map(|step| match step {
            serde_path_to_error::Segment::Seq { index } => index.to_string(),
            serde_path_to_error::Segment::Map { key } => key.clone(),
            serde_path_to_error::Segment::Enum { variant } => variant.clone(),
            serde_path_to_error::Segment::Unknown => "?".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(".");
    format!("{what} at {path}")
}
