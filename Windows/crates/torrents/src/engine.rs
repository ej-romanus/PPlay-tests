//! Runs the torrent engine while a player needs it. Its server can only be reached from this PC.

use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};

use pplay_base::net::{Answer, Ask, fetch};
use pplay_base::signal::Effect;
use pplay_base::{places, shared, untracked};
use rustc_hash::FxHashSet;
use tokio::sync::oneshot;

use crate::{Library, Machine, Magnet, Torrent, TorrentConfig, TorrentProblem, TorrentServer, TorrentStats};

/// What is there later. Dropping it calls it off.
pub type Later<T> = Pin<Box<dyn Future<Output = T>>>;

/// Who needs the engine: a player, a download, a taker of pictures. Each has one of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Player(u64);

impl Player {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Player { static NEXT: AtomicU64 = AtomicU64::new(0); Player(NEXT.fetch_add(1, Relaxed)) }
}

/// Where a player gets its torrents.
pub trait TorrentSource {
    /// Finds the torrent's files, and keeps the engine running until this player closes.
    fn open(&self, magnet: &Magnet, player: Player) -> Later<Result<Torrent, TorrentProblem>>;
    /// Counts from this call on. What is given back is only for who wants to know when the engine has stopped.
    fn close(&self, player: Player) -> Later<()>;
    /// False if the engine isn't running, or doesn't answer any more.
    fn answers(&self) -> Later<bool>;
    fn activity(&self, magnet: &Magnet) -> Later<Option<TorrentStats>>;
}

#[derive(Clone)]
pub struct TorrentEngine(pub(crate) Rc<Inside>);

pub(crate) struct Inside {
    machine: Arc<dyn Machine>,
    /// Other apps on this PC could reach the server too, but they can't guess this.
    token: String,
    folder: RefCell<Option<PathBuf>>,
    players: RefCell<FxHashSet<Player>>,
    state: Arc<Mutex<State>>,
    /// The one thread that calls the library, in the order in which it was asked: starting and stopping wait for the disk and for others. It comes with
    /// the first start, and then sleeps until it is asked again.
    pub(crate) jobs: OnceCell<mpsc::Sender<Job>>,
    /// Follows the network while the engine runs.
    watch: RefCell<Option<Effect>>,
    /// One start at a time: a second one would stop the engine that the first is starting.
    turn: tokio::sync::Mutex<()>,
}

/// What runs, for both threads.
#[derive(Default)]
struct State { running: Option<Running>, starts: u64, stops: u64 }

#[derive(Clone)]
struct Running { start: u64, server: TorrentServer }

pub(crate) enum Job {
    Start {
        folder: PathBuf,
        /// The one that gave no answer, which may still be there.
        dead: Option<u64>,
        /// How often it had been asked to stop before this.
        stops: u64,
        saves_data: bool,
        done: oneshot::Sender<Result<TorrentServer, TorrentProblem>>,
    },
    Stop(oneshot::Sender<()>),
    Upload(i64),
}

shared!(TorrentEngine);

fn held(state: &Mutex<State>) -> MutexGuard<'_, State> { state.lock().unwrap_or_else(|lost| lost.into_inner()) }

impl TorrentEngine {
    fn new() -> TorrentEngine { TorrentEngine::with(Arc::new(Library)) }

    /// With another engine than the library. There is only one library in an app, so there should be only one of these for it too.
    pub fn with(machine: Arc<dyn Machine>) -> TorrentEngine {
        TorrentEngine(Rc::new(Inside {
            machine, token: token(), folder: RefCell::default(), players: RefCell::default(), state: Arc::default(), jobs: OnceCell::new(),
            watch: RefCell::default(), turn: tokio::sync::Mutex::new(()),
        }))
    }

    /// For tests: where its files go from the next start on. Otherwise that is the app's cache.
    pub fn use_folder(&self, folder: PathBuf) { *self.0.folder.borrow_mut() = Some(folder) }

    /// Its server, while it runs.
    pub fn server(&self) -> Option<TorrentServer> { self.0.server().map(|running| running.server) }

    /// The server of an engine that answers. Starts it if need be, and starts it again if it has gone silent.
    pub fn running(&self) -> Later<Result<TorrentServer, TorrentProblem>> { let inside = self.0.clone(); Box::pin(async move { inside.running().await }) }

    /// Finds the files of what a file ending in ".torrent" describes. The link it gives names the torrent from then on.
    pub fn open_file(&self, file: Vec<u8>, player: Player) -> Later<Result<(Magnet, Torrent), TorrentProblem>> {
        let inside = self.0.clone();
        Box::pin(async move {
            inside.players.borrow_mut().insert(player);
            let server = inside.running().await?;
            let magnet = server.magnet(&ask(server.create_from(&file)).await?)?;
            let torrent = inside.find(&server, &magnet).await?;
            Ok((magnet, torrent))
        })
    }

    /// Deletes what there is of a torrent, and ends its connections. False if the engine isn't running: what it keeps then goes as soon as the room is
    /// needed.
    pub fn forget(&self, magnet: &Magnet) -> Later<bool> {
        let request = self.server().map(|server| server.remove(magnet));
        Box::pin(async move { match request { Some(request) => fetch(request).await.is_ok_and(|answer| answer.is_ok()), None => false } })
    }
}

async fn ask(request: Ask) -> Result<Answer, TorrentProblem> { fetch(request).await.map_err(TorrentProblem::Silent) }

impl TorrentSource for TorrentEngine {
    fn open(&self, magnet: &Magnet, player: Player) -> Later<Result<Torrent, TorrentProblem>> {
        let (inside, magnet) = (self.0.clone(), magnet.clone());
        Box::pin(async move {
            inside.players.borrow_mut().insert(player);
            let server = inside.running().await?;
            inside.find(&server, &magnet).await
        })
    }

    fn close(&self, player: Player) -> Later<()> {
        let is_last = { let mut players = self.0.players.borrow_mut(); players.remove(&player); players.is_empty() };
        let stopped = if is_last { self.0.stop() } else { None };
        Box::pin(async move { if let Some(stopped) = stopped { let _ = stopped.await; } })
    }

    fn answers(&self) -> Later<bool> { let inside = self.0.clone(); Box::pin(async move { inside.answering().await.is_ok() }) }

    fn activity(&self, magnet: &Magnet) -> Later<Option<TorrentStats>> {
        let request = self.server().map(|server| server.stats(magnet));
        Box::pin(async move { TorrentServer::activity(&fetch(request?).await.ok()?.body) })
    }
}

impl Inside {
    fn server(&self) -> Option<Running> { held(&self.state).running.clone() }

    async fn find(&self, server: &TorrentServer, magnet: &Magnet) -> Result<Torrent, TorrentProblem> {
        let answer = ask(server.create(magnet)).await?;
        server.torrent(magnet, &answer.body, answer.status)
    }

    /// The engine that runs and answers, or the one that should and doesn't.
    async fn answering(&self) -> Result<Running, Option<Running>> {
        let Some(running) = self.server() else { return Err(None) };
        if fetch(running.server.heartbeat()).await.is_err() { return Err(Some(running)) }
        // It may have been stopped while it answered.
        if self.server().is_some_and(|now| now.start == running.start) { Ok(running) } else { Err(None) }
    }

    async fn running(&self) -> Result<TorrentServer, TorrentProblem> {
        let _turn = self.turn.lock().await;
        let server = match self.answering().await {
            Ok(running) => running.server,
            Err(dead) => self.start(dead.map(|dead| dead.start)).await?,
        };
        self.follow_network();
        Ok(server)
    }

    async fn start(&self, dead: Option<u64>) -> Result<TorrentServer, TorrentProblem> {
        if dead.is_some() { log::warn!("The torrent engine doesn't answer any more, and starts again.") }
        let (done, started) = oneshot::channel();
        let folder = self.folder.borrow().clone().unwrap_or_else(places::cache);
        let (stops, saves_data) = (held(&self.state).stops, untracked(TorrentConfig::saves_data));
        self.send(Job::Start { folder, dead, stops, saves_data, done });
        started.await.unwrap_or_else(|_| Err(TorrentProblem::Failed(String::new())))
    }

    /// Nobody gets its address from here on, even if a start is still under way.
    fn stop(&self) -> Option<oneshot::Receiver<()>> {
        *self.watch.borrow_mut() = None;
        { let mut state = held(&self.state); state.running = None; state.stops += 1; }
        // Without the thread it never ran.
        self.jobs.get()?;
        let (done, stopped) = oneshot::channel();
        self.send(Job::Stop(done));
        Some(stopped)
    }

    /// How much others get depends on what the connection costs.
    fn follow_network(&self) {
        if self.watch.borrow().is_some() || self.server().is_none() { return }
        let Some(jobs) = self.jobs.get().cloned() else { return };
        *self.watch.borrow_mut() = Some(Effect::new(move || { let _ = jobs.send(Job::Upload(TorrentConfig::upload(TorrentConfig::saves_data()))); }));
    }

    /// What can't be sent is dropped, and whoever waits for it hears of that.
    fn send(&self, job: Job) {
        let jobs = self.jobs.get_or_init(|| {
            let (jobs, queue) = mpsc::channel();
            let (machine, state, token) = (self.machine.clone(), self.state.clone(), self.token.clone());
            let begun = std::thread::Builder::new().name("torrents".into()).spawn(move || work(&*machine, &state, &token, queue));
            if let Err(problem) = begun { log::error!("no thread for torrents: {problem}") }
            jobs
        });
        let _ = jobs.send(job);
    }
}

fn work(machine: &dyn Machine, state: &Mutex<State>, token: &str, queue: mpsc::Receiver<Job>) {
    // Kept for the next start, so that the address stays the same.
    let mut port = 0;
    for job in queue {
        match job {
            Job::Start { folder, dead, stops, saves_data, done } => {
                // A player that closed in the meantime called this off.
                if done.is_closed() { continue }
                // One that was called off just now can have started it all the same.
                let there = { let state = held(state); state.running.clone().filter(|running| state.stops == stops && Some(running.start) != dead) };
                if let Some(there) = there { let _ = done.send(Ok(there.server)); continue }
                held(state).running = None;
                machine.stop();
                let started = TorrentConfig::new(&folder, token, port, saves_data)
                    .map_err(|problem| problem.to_string())
                    .and_then(|config| machine.start(&config.text()));
                port = started.as_ref().copied().unwrap_or(0);
                let started = started.map(|port| {
                    let server = TorrentServer::new(port, token);
                    let mut state = held(state);
                    state.starts += 1;
                    if state.stops == stops { state.running = Some(Running { start: state.starts, server: server.clone() }) }
                    server
                });
                let _ = done.send(started.map_err(|reason| { log::error!("The torrent engine didn't start: {reason}"); TorrentProblem::Failed(reason) }));
            }
            Job::Stop(done) => { machine.stop(); let _ = done.send(()); }
            Job::Upload(bytes_per_second) => machine.set_upload(bytes_per_second),
        }
    }
    machine.stop();
}

/// 32 letters and digits that nobody can guess.
fn token() -> String {
    let mut bytes = [0u8; 16];
    // Windows has never failed to give any, and without them nobody would be safe from anything.
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
