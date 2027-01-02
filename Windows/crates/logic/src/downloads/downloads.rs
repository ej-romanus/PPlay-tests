//! The films and episodes that are kept on this device.

use super::{AwayWork, Download, DownloadError, DownloadFolder, DownloadId, DownloadList, DownloadOrigin, DownloadPace, DownloadProblem, DownloadSign, DownloadState,
            DownloadSubtitles, Ending, FreshSource, LinkEvent, LinkFetcher, NoTorrents, OfferedSubtitles, TorrentCopy, TorrentLoads, Unkept, words_at};
use super::fresh_source::is_playlist;
use crate::core::{Core, DownloadEar, Episode, Source, Url};
use crate::platform::{Device, Lane, Later};
use crate::player::skips::{SkipFinder, VideoNumber};
use crate::player::{PlayerItem, PlayerSubtitle, Screen, StandInClip};
use crate::shell::{FilmAbout, TitleRef};
use crate::updates::Notices;
use pplay_base::exec::{Task, seconds};
use pplay_base::net::NetError;
use pplay_base::seal::{Problem, Seal};
use pplay_base::signal::Effect;
use pplay_base::{Date, Settings, Signal, TaskSlot, blocking, clock, net, places, spawn};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Why nothing comes in, although nothing is wrong with the downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold { Wifi, Connection }

/// More at once would only share the same connection.
const MOST: usize = 2;
const MOST_RENEWALS: usize = 4;
/// How long each waits for better times, each time.
const REST: [f64; 7] = [60.0, 5.0 * 60.0, 15.0 * 60.0, 60.0 * 60.0, 60.0 * 60.0, 60.0 * 60.0, 6.0 * 3600.0];
const MOST_RESTS: usize = 30;
const SEEN_KEY: &str = "DownloadsFailedSeen";

/// What is known of one while it runs, before the screens hear of it.
struct Run {
    number: u64,
    start: i64,
    bytes: i64,
    size: Option<i64>,
    pace: DownloadPace,
    copy: Option<Rc<dyn TorrentCopy>>,
    work: Option<Task>,
    resumed: bool,
}

impl Run {
    fn new(number: u64, item: &Download) -> Run {
        Run { number, start: item.bytes, bytes: item.bytes, size: None, pace: DownloadPace::default(), copy: None, work: None, resumed: false }
    }

    fn here(&self) -> i64 { self.copy.as_ref().map_or(0, |copy| copy.written()).max(self.bytes) }
}

/// How the device is connected.
#[derive(Clone, Copy, PartialEq)]
struct Net { is_there: bool, is_dear: bool }

/// What it is made with. The app uses [`Downloads::shared`].
pub struct DownloadsWith {
    pub folder: PathBuf,
    pub unkept: Unkept,
    pub room: Arc<dyn Fn(&Path) -> i64 + Send + Sync>,
    pub seal: Box<dyn Fn() -> Result<Seal, Problem> + Send + Sync>,
}

impl DownloadsWith {
    pub fn new(folder: PathBuf) -> DownloadsWith {
        DownloadsWith { folder, unkept: Rc::new(|url| Box::pin(words_at(url))), room: Arc::new(DownloadFolder::room), seal: Box::new(Seal::current) }
    }
}

/// The films and episodes that are kept on this device.
///
/// PPlay fetches them itself, so they come in while it runs, also without a window, and go on where they were when it is opened again. Torrents need
/// their engine, which the app gives with [`Downloads::set_torrents`].
pub struct Downloads {
    items: Signal<Arc<Vec<Download>>>,
    /// How they stand, for outside of their page. It changes rarely.
    pub sign: Signal<DownloadSign>,
    /// What is left on the device.
    pub free: Signal<i64>,
    only_wifi: Signal<bool>,
    /// `None` as well while the system hasn't said anything yet.
    pub hold: Signal<Option<Hold>>,
    /// Until all of this is here, mobile data may be used.
    pub uses_mobile_once: Signal<bool>,
    keeps_ahead: Signal<bool>,
    spare: Signal<i64>,
    takes_smaller: Signal<bool>,

    on_new: RefCell<Rc<dyn Fn(&TitleRef, &[Episode])>>,
    on_done: RefCell<Rc<dyn Fn(Download) -> Later<()>>>,
    away: OnceCell<&'static AwayWork>,
    telling: Lane,
    folder: DownloadFolder,
    torrents: RefCell<Rc<dyn TorrentLoads>>,
    length: RefCell<Rc<dyn Fn(PathBuf) -> Later<Option<f64>>>>,
    links: LinkFetcher,
    room: Arc<dyn Fn(&Path) -> i64 + Send + Sync>,
    unkept: Unkept,

    next_run: Cell<u64>,
    runs: RefCell<FxHashMap<DownloadId, Run>>,
    /// The end of a run that was stopped. The next one waits for it.
    stopping: RefCell<FxHashMap<DownloadId, Rc<Ending>>>,
    /// How often one was tried in a row without getting anything.
    misses: RefCell<FxHashMap<DownloadId, usize>>,
    retrying: RefCell<FxHashMap<DownloadId, Task>>,
    /// How often each was given a new link since it was last started by hand, and the links that were no good.
    renewals: RefCell<FxHashMap<DownloadId, usize>>,
    tried: RefCell<FxHashMap<DownloadId, FxHashSet<Url>>>,
    /// How often each waited for better times.
    rests: RefCell<FxHashMap<DownloadId, usize>>,
    /// Those whose subtitles are being fetched.
    asking: RefCell<FxHashSet<DownloadId>>,
    clock: TaskSlot,
    connection: RefCell<Option<Effect>>,
    /// `None` until the system has said so.
    net: Cell<Option<Net>>,
    /// Tests say themselves how the device is connected.
    pub asks_the_system: Cell<bool>,
    /// Nothing is saved before the list was read.
    has_loaded: Cell<bool>,
    /// The app is on screen, so links may start.
    is_awake: Cell<bool>,
    waking: TaskSlot,
}

impl Downloads {
    /// How many episodes come by themselves.
    pub const AHEAD: usize = 2;

    pub fn shared() -> &'static Downloads {
        thread_local! { static SHARED: OnceCell<&'static Downloads> = const { OnceCell::new() }; }
        SHARED.with(|shared| *shared.get_or_init(|| {
            let downloads = Downloads::with(DownloadsWith::new(places::kept().join("Downloads")));
            // Whoever looks at PPlay sees it there.
            downloads.set_on_done(|download| Box::pin(async move { if !Device::is_in_front() { Notices::shared().say(&download).await } }));
            let _ = downloads.away.set(AwayWork::shared());
            downloads.set_on_new(|title, episodes| {
                let Some(number) = VideoNumber::among(title, title.video.as_deref(), episodes) else { return };
                spawn(async move { SkipFinder::default().learn(&number).await });
            });
            downloads
        }))
    }

    /// It lives as long as the app, because its work outlives every page.
    pub fn with(with: DownloadsWith) -> &'static Downloads {
        let folder = DownloadFolder::new(with.folder, with.seal);
        let downloads: &'static Downloads = Box::leak(Box::new(Downloads {
            items: Signal::default(), sign: Signal::new(DownloadSign::None), free: Signal::new(0), only_wifi: Signal::new(Kept::only_wifi()), hold: Signal::new(None),
            uses_mobile_once: Signal::new(false), keeps_ahead: Signal::new(Kept::keeps_ahead()), spare: Signal::new(Kept::spare()),
            takes_smaller: Signal::new(Kept::takes_smaller()), on_new: RefCell::new(Rc::new(|_, _| {})),
            on_done: RefCell::new(Rc::new(|_| Box::pin(async {}))), away: OnceCell::new(), telling: Lane::default(), links: LinkFetcher::new(folder.clone()), folder,
            torrents: RefCell::new(Rc::new(NoTorrents)), length: RefCell::new(Rc::new(|_| Box::pin(async { None }))), room: with.room, unkept: with.unkept,
            next_run: Cell::new(1), runs: RefCell::default(), stopping: RefCell::default(), misses: RefCell::default(), retrying: RefCell::default(),
            renewals: RefCell::default(), tried: RefCell::default(), rests: RefCell::default(), asking: RefCell::default(), clock: TaskSlot::new(),
            connection: RefCell::default(), net: Cell::new(None), asks_the_system: Cell::new(true), has_loaded: Cell::new(false), is_awake: Cell::new(false),
            waking: TaskSlot::new(),
        }));
        downloads.load();
        downloads.links.listen(|id, event| downloads.hear(id, event));
        downloads
    }

    /// Who has the engine for films that people share.
    pub fn set_torrents(&self, torrents: Rc<dyn TorrentLoads>) { *self.torrents.borrow_mut() = torrents }
    /// Who can say how long the film in a file is, in seconds.
    pub fn set_film_length(&self, length: impl Fn(PathBuf) -> Later<Option<f64>> + 'static) { *self.length.borrow_mut() = Rc::new(length) }
    /// Hears of each that is complete.
    pub fn set_on_done(&self, done: impl Fn(Download) -> Later<()> + 'static) { *self.on_done.borrow_mut() = Rc::new(done) }
    /// It was asked for just now. The episodes are those of its series, as far as they are known.
    pub fn set_on_new(&self, new: impl Fn(&TitleRef, &[Episode]) + 'static) { *self.on_new.borrow_mut() = Rc::new(new) }

    /// Newest first. While something comes in, this changes once a second.
    pub fn items(&self) -> Arc<Vec<Download>> { self.items.get() }

    // How downloads work

    pub fn only_wifi(&self) -> bool { self.only_wifi.get() }
    pub fn set_only_wifi(&'static self, only: bool) {
        if only == self.only_wifi.peek() { return }
        self.only_wifi.set(only);
        Settings::set(Kept::ONLY_WIFI, only);
        self.uses_mobile_once.set(false);
        self.start_over();
    }

    /// Of a series that is watched from the device, the next episodes come by themselves and the watched ones go.
    pub fn keeps_ahead(&self) -> bool { self.keeps_ahead.get() }
    pub fn set_keeps_ahead(&self, keeps: bool) {
        if keeps == self.keeps_ahead.peek() { return }
        self.keeps_ahead.set(keeps);
        Settings::set(Kept::AHEAD, keeps);
    }

    /// This much always stays free.
    pub fn spare(&self) -> i64 { self.spare.get() }
    pub fn set_spare(&'static self, spare: i64) {
        if spare == self.spare.peek() { return }
        self.spare.set(spare);
        Settings::set(Kept::SPARE, spare);
        spawn(self.measure_and_go_on());
    }

    /// Films and episodes that get a source by themselves come as smaller files.
    pub fn takes_smaller(&self) -> bool { self.takes_smaller.get() }
    pub fn set_takes_smaller(&self, takes: bool) {
        if takes == self.takes_smaller.peek() { return }
        self.takes_smaller.set(takes);
        Settings::set(Kept::SMALLER, takes);
    }

    /// Something else changed the settings.
    pub fn read_again(&'static self) {
        self.set_only_wifi(Kept::only_wifi());
        self.set_keeps_ahead(Kept::keeps_ahead());
        self.set_spare(Kept::spare());
        self.set_takes_smaller(Kept::takes_smaller());
    }

    pub fn use_mobile_once(&'static self) {
        if !self.is_only_wifi() { return }
        self.uses_mobile_once.set(true);
        self.start_over();
    }

    fn is_only_wifi(&self) -> bool { self.only_wifi.peek() && !self.uses_mobile_once.peek() }

    /// What is on its way began under another rule.
    fn start_over(&'static self) {
        for id in self.ids(|item| item.state == DownloadState::Running) {
            self.halt(id);
            self.change(id, |item| item.state = DownloadState::Waiting);
        }
        self.look_at_hold();
        self.pump();
    }

    /// The largest file that comes by itself. `None` for as large as there is room.
    pub fn cap(&self, is_episode: bool) -> Option<i64> { self.takes_smaller.peek().then_some(if is_episode { 4 << 30 } else { 12 << 30 }) }

    pub fn used(&self) -> i64 { self.items.with(|items| items.iter().map(|item| item.bytes).sum()) }

    /// What those on their way will still take.
    fn promised(&self) -> i64 { self.items.peek_with(|items| items.iter().filter(|item| item.is_moving()).map(Download::missing).sum()) }

    /// As many run as may, so the others wait for their turn.
    pub fn is_full(&self) -> bool { self.items.with(|items| items.iter().filter(|item| item.state == DownloadState::Running).count() >= MOST) }

    // Outside of their page

    fn look_at_sign(&self) {
        let seen = pplay_base::untracked(|| Settings::texts(SEEN_KEY)).unwrap_or_default();
        self.sign.set(self.items.peek_with(|items| DownloadSign::new(items, &seen)));
    }

    /// The viewer has the list in front of them. What failed until now needs no mark any more.
    pub fn see_failed(&self) {
        let failed = self.ids(|item| item.state.is_failed()).into_iter().map(|id| pplay_base::settings::Value::Text(id.to_string())).collect();
        Settings::set(SEEN_KEY, pplay_base::settings::Value::List(failed));
        self.look_at_sign();
    }

    fn load(&self) {
        if self.has_loaded.get() { return }
        let Some(mut stored) = self.folder.read() else { return };
        self.has_loaded.set(true);
        for item in &mut stored {
            (item.speed, item.is_renewing) = (None, None);
            // All of them stopped with the app.
            if item.state == DownloadState::Running { item.state = DownloadState::Waiting }
        }
        if !stored.is_empty() { self.edit(|items| items.extend(stored)) }
    }

    // What the screens ask for

    /// Starts to keep a source of the title that is open in the core. An earlier download of the same film makes way.
    /// - `addon`: the name of the one that has it.
    /// - `is_picked`: by hand, so no other source may take its place when this one fails.
    pub async fn add(&'static self, source: &Source, title: &TitleRef, about: FilmAbout, addon: Option<&str>, is_picked: bool, core: &'static Core)
        -> Result<(), DownloadError> {
        let found = core.resolve(&source.id).await?;
        let film = PlayerItem::of(&found.playback).ok_or(DownloadProblem::NoAddress)?;
        let size = found.size.or(source.size).filter(|size| *size > 0);
        let mut origin = DownloadOrigin {
            source: source.id.clone(), saved: found.saved.clone(), headers: film.headers, magnet: film.magnet, file: found.file.clone(),
            asks_subtitles: found.more_subtitles.clone(), is_picked: Some(is_picked), addon: addon.map(str::to_owned),
            subtitles_from: Some(found.more_subtitles.clone()), promised: size, ..DownloadOrigin::default()
        };
        if origin.magnet.is_none() {
            if !matches!(film.url.scheme(), "http" | "https") { return Err(DownloadProblem::NoAddress.into()) }
            if is_playlist(&film.url) { return Err(DownloadProblem::NotAFile.into()) }
            origin.url = Some(film.url);
        }
        origin.offered = film.subtitles.into_iter().map(|one| OfferedSubtitles { url: one.url, title: one.title, language: one.language }).collect();

        self.measure().await;
        let earlier = pplay_base::untracked(|| self.find(&title.id, title.video.as_deref()));
        if earlier.as_ref().is_some_and(|earlier| earlier.origin.source == source.id && (earlier.is_playable() || earlier.is_moving())) { return Ok(()) }
        // The one that makes way needs no more room.
        let others = self.promised() - earlier.as_ref().filter(|earlier| earlier.is_moving()).map_or(0, Download::missing);
        if size.unwrap_or(0) + others + self.spare.peek() >= self.free.peek() { return Err(DownloadProblem::NoRoom.into()) }
        if let Some(earlier) = earlier { self.remove(earlier.id) }
        let folder = self.folder.clone();
        blocking(move || folder.prepare()).await?;
        let open = pplay_base::untracked(|| core.is_at(title)).then(|| core.title.peek()).flatten();
        let details = open.as_ref().and_then(|open| open.details.as_ref());
        let mut item = Download::new(title.clone(), about, origin);
        item.size = size;
        (item.countries, item.genres) = (details.map(|details| details.countries.clone()), details.map(|details| details.genres.clone()));
        let id = item.id;
        self.edit(|items| items.insert(0, item));
        self.save();
        self.pump();
        self.fetch_subtitles(id);
        let on_new = self.on_new.borrow().clone();
        on_new(title, details.map_or(&[], |details| &details.videos));
        Ok(())
    }

    pub fn pause(&'static self, id: DownloadId) {
        if !self.look(id, Download::is_moving).unwrap_or(false) { return }
        self.halt(id);
        self.change(id, |item| item.state = DownloadState::Paused);
        self.pump();
    }

    pub fn pause_all(&'static self) { for id in self.ids(Download::is_moving) { self.pause(id) } }

    pub fn resume_all(&'static self) { for id in self.ids(|item| item.state == DownloadState::Paused).into_iter().rev() { self.resume(id) } }

    pub fn retry_all(&'static self) { for id in self.ids(|item| item.state.is_failed()).into_iter().rev() { self.resume(id) } }

    /// It waits, and others start before it.
    pub fn waits_behind(&self, id: DownloadId) -> bool {
        self.items.with(|items| {
            let mut waiting = items.iter().rev().filter(|item| item.state == DownloadState::Waiting).map(|item| item.id);
            waiting.next() != Some(id) && waiting.any(|other| other == id)
        })
    }

    /// This one starts before the others that wait. What runs goes on.
    pub fn put_first(&'static self, id: DownloadId) {
        let places = self.items.peek_with(|items| {
            let place = items.iter().position(|item| item.id == id && item.state == DownloadState::Waiting)?;
            Some((place, items.iter().rposition(|item| item.state == DownloadState::Waiting)?))
        });
        let Some((place, last)) = places.filter(|(place, last)| place != last) else { return };
        self.edit(|items| { let item = items.remove(place); items.insert(last, item) });
        self.save();
        self.pump();
    }

    /// Also tries a failed one again.
    pub fn resume(&'static self, id: DownloadId) {
        if !self.look(id, |item| !matches!(item.state, DownloadState::Done | DownloadState::Running)).unwrap_or(false) { return }
        self.halt(id);
        self.forget(id);
        self.change(id, |item| (item.state, item.again, item.lacks_room) = (DownloadState::Waiting, None, None));
        self.pump();
    }

    /// Nothing of what went wrong so far counts any more.
    fn forget(&self, id: DownloadId) {
        self.misses.borrow_mut().remove(&id);
        self.rests.borrow_mut().remove(&id);
        self.renewals.borrow_mut().remove(&id);
        self.tried.borrow_mut().remove(&id);
    }

    pub fn remove(&'static self, id: DownloadId) {
        if self.look(id, |_| ()).is_none() { return }
        // Its run is stopped first, because that looks at what it is.
        self.halt(id);
        self.edit(|items| items.retain(|item| item.id != id));
        self.save();
        self.forget(id);
        let ended = self.stopping.borrow_mut().remove(&id);
        spawn(async move {
            if let Some(ended) = ended { ended.wait().await }
            self.folder.remove(id).await;
            self.measure_and_go_on().await;
        });
        self.pump();
    }

    /// The time that torrents got after PPlay was left is over.
    /// - `paused`: they wait for the viewer, instead of until PPlay is open again.
    pub fn leave_torrents(&'static self, paused: bool) {
        let is_left = |item: &Download| item.origin.magnet.is_some()
            && (item.state == DownloadState::Running || paused && item.state == DownloadState::Waiting);
        for id in self.ids(is_left) {
            self.halt(id);
            self.change(id, |item| item.state = if paused { DownloadState::Paused } else { DownloadState::Waiting });
        }
        self.flush();
    }

    /// Those that were stopped have closed their files.
    pub async fn settled(&self) {
        let all: Vec<_> = self.stopping.borrow().values().cloned().collect();
        for ended in all { ended.wait().await }
    }

    pub fn remove_all(&'static self) { for id in self.ids(|_| true) { self.remove(id) } }

    pub fn find(&self, title: &str, video: Option<&str>) -> Option<Download> {
        self.items.with(|items| items.iter().find(|item| item.title.id == title && (item.title.video.as_deref() == video || !item.title.is_series())).cloned())
    }

    /// The film or episode, if all of it is here.
    pub fn finished(&self, title: &TitleRef) -> Option<Download> { self.items.with(|items| items.finished(title).cloned()) }

    /// What to hand to a player. `None` for one that isn't complete, or whose file is gone.
    pub fn item(&self, download: &Download) -> Option<PlayerItem> {
        let file = self.folder.file(download.file.as_deref().filter(|_| download.is_playable())?);
        if !file.exists() { return None }
        let about = &download.about;
        let title = match &about.detail { Some(detail) => format!("{}, {detail}", about.title), None => about.title.clone() };
        let subtitles = download.subtitles.iter().filter_map(|one| {
            Some(PlayerSubtitle { url: Url::from_file_path(self.folder.file(&one.file)).ok()?, title: one.title.clone(), language: one.language.clone(), addon: None })
        }).collect();
        Some(PlayerItem { keeps_title: true, subtitles, start: download.place, ..PlayerItem::new(Url::from_file_path(file).ok()?, title) })
    }

    /// What plays it from the device tells this how it goes.
    pub fn ear(&'static self, id: DownloadId) -> Rc<dyn DownloadEar> { Rc::new(Ear { downloads: self, id }) }

    /// The viewer watches this one from the device.
    /// - `episodes`: what comes after it.
    pub fn watches(&'static self, id: DownloadId, episodes: &[Episode]) {
        if !self.keeps_ahead.peek() { return }
        let Some(one) = self.look(id, Download::clone) else { return };
        let is_new = |episode: &&Episode| pplay_base::untracked(|| self.find(&one.title.id, Some(&episode.id))).is_none();
        let next: Vec<Download> = episodes.iter().take(Downloads::AHEAD).filter(is_new).filter_map(|episode| one.next(episode)).collect();
        if next.is_empty() { return }
        let ids: Vec<DownloadId> = next.iter().map(|item| item.id).collect();
        for item in next {
            // They are about as large as this one. Nobody asked for them, so nobody is told when there is no room.
            if one.bytes + self.promised() + self.spare.peek() >= self.free.peek() { break }
            self.edit(|items| items.insert(0, item));
        }
        self.save();
        self.pump();
        for id in ids { self.fetch_subtitles(id) }
    }

    /// The viewer has seen this one to the end, and has closed it.
    pub fn watched(&'static self, id: DownloadId) {
        if self.keeps_ahead.peek() && self.look(id, Download::is_episode) == Some(true) { self.remove(id) } else { self.change(id, |item| item.is_seen = Some(true)) }
    }

    /// Where the viewer stopped, for when the account has no place for it.
    pub fn keep(&self, place: f64, id: DownloadId) { self.change(id, |item| item.place = place) }

    /// The core has the page of a title that may have been kept before PPlay kept this with it.
    pub fn learn(&self, countries: &[String], genres: &[String], title: &TitleRef) {
        let id = self.items.peek_with(|items| items.finished(title).filter(|one| one.countries.is_none()).map(|one| one.id));
        if let Some(id) = id { self.change(id, |item| (item.countries, item.genres) = (Some(countries.to_vec()), Some(genres.to_vec()))) }
    }

    // The app's life

    /// The app is on screen. Goes on with what isn't complete, and does nothing if there is none.
    pub fn wake(&'static self) {
        self.load();
        spawn(self.measure_and_go_on());
        for id in self.ids(|item| item.again.is_some()) { self.try_later(id) }
        if !self.any(Download::is_moving) { return }
        if self.is_awake.get() { return self.pump() }
        if self.waking.is_busy() { return }
        self.waking.start(async {
            self.is_awake.set(true);
            self.pump();
            for id in self.ids(|item| !item.origin.asks_subtitles.is_empty() || !item.origin.offered.is_empty()) { self.fetch_subtitles(id) }
        });
    }

    // Taking turns

    fn pump(&'static self) {
        self.follow_connection();
        if !self.is_awake.get() {
            if self.any(|item| item.state == DownloadState::Waiting) && !self.waking.is_busy() { self.wake() }
            return;
        }
        for id in self.ids(|item| item.state == DownloadState::Waiting).into_iter().rev() {
            if self.runs.borrow().len() >= MOST { break }
            // Starting one that fails at once starts others, so each is looked up again.
            let item = self.look(id, |item| (item.state == DownloadState::Waiting).then(|| item.clone())).flatten();
            let Some(item) = item.filter(|_| !self.retrying.borrow().contains_key(&id) && !self.runs.borrow().contains_key(&id)) else { continue };
            if !self.fits(&item) { self.change(id, |item| (item.state, item.lacks_room) = (full(), Some(true))) }
            else if item.origin.magnet.is_some() { if self.may_use_torrents() { self.start_torrent(&item) } }
            else if self.may_use_links() { self.start_link(&item) }
        }
        self.tick();
        if let Some(away) = self.away.get() { away.follow(self) }
    }

    fn run_number(&self) -> u64 { self.next_run.replace(self.next_run.get() + 1) }
    fn is_running(&self, id: DownloadId, number: u64) -> bool { self.runs.borrow().get(&id).is_some_and(|run| run.number == number) }
    fn with_run<T>(&self, id: DownloadId, work: impl FnOnce(&mut Run) -> T) -> Option<T> { self.runs.borrow_mut().get_mut(&id).map(work) }

    fn start_link(&'static self, item: &Download) {
        let id = item.id;
        let Some(url) = item.origin.url.clone() else { return self.fail(id, DownloadProblem::NoAddress.into()) };
        let (number, headers) = (self.run_number(), item.origin.headers.clone());
        let before = self.stopping.borrow_mut().remove(&id);
        let mut run = Run::new(number, item);
        self.change(id, |item| item.state = DownloadState::Running);
        run.work = Some(spawn(async move {
            if let Some(before) = before { before.wait().await }
            if self.is_running(id, number) { self.links.start(id, url, headers) }
        }));
        self.runs.borrow_mut().insert(id, run);
    }

    fn start_torrent(&'static self, item: &Download) {
        let Some(magnet) = item.origin.magnet.clone() else { return };
        let (id, number, had) = (item.id, self.run_number(), item.bytes);
        let before = self.stopping.borrow_mut().remove(&id);
        let mut run = Run::new(number, item);
        self.change(id, |item| item.state = DownloadState::Running);
        let torrents = self.torrents.borrow().clone();
        run.work = Some(spawn(async move {
            if let Some(before) = before { before.wait().await }
            // Also when it is called off.
            let _seat = Seat { torrents: torrents.clone(), number };
            let work = async {
                let film = torrents.open(&magnet, number).await?;
                let copy = torrents.copy(self.folder.part(id));
                self.with_run(id, |run| (run.copy, run.size) = (Some(copy.clone()), Some(film.length)));
                self.measure().await;
                if film.length - had + self.spare.peek() >= self.free.peek() { return Err(DownloadError::from(DownloadProblem::NoRoom)) }
                copy.run(&film).await?;
                Ok(film)
            };
            match work.await {
                Ok(film) => self.complete(id, number, self.folder.part(id), Download::ending(&[Some(&film.name)], None)).await,
                Err(error) => {
                    let is_alive = torrents.answers().await;
                    if self.is_running(id, number) { self.stopped(id, error.clone(), is_alive && !matches!(error, DownloadError::Net(_))) }
                }
            }
        }));
        self.runs.borrow_mut().insert(id, run);
    }

    /// Ends a run without saying what comes next.
    fn halt(&'static self, id: DownloadId) {
        if let Some(task) = self.retrying.borrow_mut().remove(&id) { task.cancel() }
        self.change(id, |item| item.is_renewing = None);
        let Some(run) = self.runs.borrow_mut().remove(&id) else { return };
        self.note(id, &run);
        self.change(id, |item| item.speed = None);
        if let Some(work) = run.work { work.cancel() }
        let ended = self.links.pause(id);
        self.stopping.borrow_mut().insert(id, ended);
    }

    // How it goes

    fn hear(&'static self, id: DownloadId, event: LinkEvent) {
        let Some(item) = self.look(id, |item| (!item.is_playable()).then(|| item.clone())).flatten() else { self.links.drop(id); return };
        match event {
            LinkEvent::Began { from } => { self.with_run(id, |run| (run.start, run.bytes, run.resumed) = (from, from, from > 0)); }
            LinkEvent::Got { bytes, size } => {
                let is_first = self.with_run(id, |run| run.size.is_none()).unwrap_or(false);
                if let Some(size) = size.filter(|_| is_first) && StandInClip::is_too_small(size, item.origin.promised) { return self.is_no_film(id) }
                self.with_run(id, |run| { run.bytes = bytes; if size.is_some() { run.size = size } });
            }
            LinkEvent::Finished { file, name, r#type } => {
                let of_link = item.origin.url.as_ref().and_then(|url| url.path_segments()?.next_back());
                let names = [item.origin.file.as_deref(), name.as_deref(), of_link];
                let ending = Download::ending(&names, r#type.as_deref());
                let called = names.into_iter().flatten().next().unwrap_or_default().to_owned();
                let number = self.with_run(id, |run| run.number).unwrap_or_else(|| {
                    let number = self.run_number();
                    self.runs.borrow_mut().insert(id, Run::new(number, &item));
                    number
                });
                let work = spawn(async move {
                    let path = file.clone();
                    let size = blocking(move || std::fs::metadata(path).map_or(0, |file| file.len() as i64)).await;
                    if StandInClip::is_too_small(size, item.origin.promised) { return self.is_no_film(id) }
                    // The add-on didn't say how large the film is, and this is very small. Its length tells whether it is one.
                    if item.origin.promised.is_none() && size < StandInClip::MOST && VideoNumber::of(&item.title, item.title.video.as_deref()).is_some() {
                        let length = self.length.borrow().clone();
                        let length = length(file.clone()).await.unwrap_or(0.0);
                        if length.is_finite() && StandInClip::is_one(&called, length, true) { return self.is_no_film(id) }
                    }
                    self.complete(id, number, file, ending).await;
                });
                self.with_run(id, |run| run.work = Some(work));
                self.change(id, |item| item.state = DownloadState::Running);
            }
            LinkEvent::Stopped(error) => if item.state == DownloadState::Running { self.stopped(id, error, false) },
            LinkEvent::Refused(problem) => self.fail(id, problem.into()),
        }
    }

    /// The service will have the film itself later.
    fn is_no_film(&'static self, id: DownloadId) {
        self.links.drop(id);
        self.with_run(id, |run| run.bytes = 0);
        self.fail(id, DownloadProblem::NotReady.into());
    }

    async fn complete(&'static self, id: DownloadId, number: u64, file: PathBuf, ending: &str) {
        let name = format!("{id}.{ending}");
        let size = self.folder.take(file, name.clone()).await;
        if !self.is_running(id, number) { return }
        let size = match size { Ok(size) => size, Err(error) => return self.fail(id, error.into()) };
        self.folder.drop_resume(id);
        self.runs.borrow_mut().remove(&id);
        self.forget(id);
        self.change(id, |item| {
            (item.state, item.file) = (DownloadState::Done, Some(name));
            (item.bytes, item.size, item.speed, item.lacks_room) = (size, Some(size), None, None);
        });
        if let Some(done) = self.look(id, Download::clone) {
            let on_done = self.on_done.borrow().clone();
            drop(self.telling.add(async move { on_done(done).await }));
        }
        spawn(self.measure_and_go_on());
        self.pump();
    }

    /// Tries again as long as that gets it further, and a few times when it doesn't.
    fn stopped(&'static self, id: DownloadId, error: DownloadError, is_certain: bool) {
        let Some((gained, resumed)) = self.with_run(id, |run| (run.here() > run.start, run.resumed)) else { return };
        let misses = if gained { 0 } else { self.misses.borrow().get(&id).copied().unwrap_or(0) + 1 };
        self.misses.borrow_mut().insert(id, misses);
        // What it went on from was no good, so the next try starts over.
        if resumed && !gained { self.folder.drop_resume(id) }
        if is_certain && !gained || misses >= 3 { return self.fail(id, error) }
        if let Some(run) = self.runs.borrow_mut().remove(&id) { self.note(id, &run) }
        self.change(id, |item| (item.state, item.speed) = (DownloadState::Waiting, None));
        self.retry(id, async move {
            seconds(3.0).await;
            self.retrying.borrow_mut().remove(&id);
            self.pump();
        });
        self.pump();
    }

    /// In the place of an earlier one.
    fn retry(&self, id: DownloadId, work: impl Future<Output = ()> + 'static) {
        let before = self.retrying.borrow_mut().insert(id, spawn(work));
        if let Some(before) = before { before.cancel() }
    }

    fn fail(&'static self, id: DownloadId, error: DownloadError) {
        if let Some(run) = self.runs.borrow_mut().remove(&id) { self.note(id, &run) }
        let Some(item) = self.look(id, Download::clone) else { return };
        if error.is_about_the_link() && item.origin.magnet.is_none() && self.renewals.borrow().get(&id).copied().unwrap_or(0) < MOST_RENEWALS {
            return self.renew(item, error);
        }
        let rests = self.rests.borrow().get(&id).copied().unwrap_or(0);
        let passes = error.passes() && rests < MOST_RESTS;
        self.change(id, |item| {
            (item.state, item.speed, item.is_renewing) = (DownloadState::Failed(error.to_string()), None, None);
            item.again = passes.then(|| Date::now() + REST[rests.min(REST.len() - 1)]);
            item.lacks_room = (error.problem() == Some(DownloadProblem::NoRoom)).then_some(true);
            // The clip's size says nothing about the film.
            if error.problem() == Some(DownloadProblem::NotReady) { (item.bytes, item.size) = (0, item.origin.promised) }
        });
        if passes {
            self.rests.borrow_mut().insert(id, rests + 1);
            self.try_later(id);
        }
        self.pump();
    }

    // Recovering

    /// Links run out, often within a day. The add-on gives a new one for the same file, or has another that will do.
    fn renew(&'static self, item: Download, why: DownloadError) {
        let id = item.id;
        *self.renewals.borrow_mut().entry(id).or_default() += 1;
        self.change(id, |item| (item.state, item.speed, item.is_renewing) = (DownloadState::Waiting, None, Some(true)));
        self.retry(id, async move {
            if let Some(url) = &item.origin.url { self.tried.borrow_mut().entry(id).or_default().insert(url.clone()); }
            let (mut found, mut has_answer) = (None, false);
            if let Some(source) = FreshSource::new(&item.origin.saved) && let Some(answer) = (self.unkept)(source.address.clone()).await {
                has_answer = true;
                let (tried, title) = (self.tried.borrow().get(&id).cloned().unwrap_or_default(), item.title.clone());
                let (may_change, cap) = (item.origin.is_picked == Some(false), self.cap(item.is_episode()));
                found = blocking(move || source.choose(&answer, &tried, may_change, Some(&title), cap, &Screen::current())).await;
            }
            self.retrying.borrow_mut().remove(&id);
            if found.is_none() && item.origin.came_by_itself == Some(true) && item.origin.url.is_none() {
                // The add-on doesn't have it. The viewer never asked for it, so it goes without a word.
                if has_answer { return self.remove(id) }
                self.renewals.borrow_mut().remove(&id);
                return self.fail(id, NetError::Offline.into());
            }
            let Some(found) = found else {
                self.renewals.borrow_mut().insert(id, MOST_RENEWALS);
                return self.fail(id, why);
            };
            // Nothing of what is there fits to another link.
            self.folder.drop_resume(id);
            self.change(id, |item| {
                (item.is_renewing, item.bytes) = (None, 0);
                (item.origin.url, item.origin.headers) = (Some(found.url), found.headers);
                if found.file.is_some() { item.origin.file = found.file }
                if found.size.is_some() { item.origin.promised = found.size }
                let Some(saved) = found.saved else { return };
                (item.origin.saved, item.origin.source, item.size) = (saved, String::new(), found.size);
                item.about.source = Some([found.summary.as_deref(), item.origin.addon.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" from "));
            });
            self.pump();
        });
        self.pump();
    }

    /// For what failed and can pass: once its time has come, and at the latest when PPlay is opened after that.
    fn try_later(&'static self, id: DownloadId) {
        if self.retrying.borrow().contains_key(&id) { return }
        let Some(again) = self.look(id, |item| item.again).flatten() else { return };
        self.retry(id, async move {
            seconds(again - Date::now()).await;
            self.retrying.borrow_mut().remove(&id);
            self.misses.borrow_mut().remove(&id);
            self.change(id, |item| (item.state, item.again) = (DownloadState::Waiting, None));
            self.pump();
        });
    }

    fn note(&self, id: DownloadId, run: &Run) {
        self.change(id, |item| {
            item.bytes = run.here();
            if run.size.is_some() { item.size = run.size }
        });
    }

    /// Tells the screens how far it is, once a second, for as long as anything runs.
    fn tick(&'static self) {
        if self.clock.is_busy() || self.runs.borrow().is_empty() { return }
        self.clock.start(async {
            let mut beats = 0;
            while !self.runs.borrow().is_empty() {
                seconds(1.0).await;
                beats += 1;
                self.show();
                if beats % 10 == 0 {
                    self.save();
                    self.measure().await;
                    if self.free.peek() < self.spare.peek() { self.stop_for_room() }
                }
            }
        });
    }

    fn show(&self) {
        let now = clock::now();
        let mut items = self.items.peek();
        for (id, run) in self.runs.borrow_mut().iter_mut() {
            let Some(place) = items.iter().position(|item| item.id == *id) else { continue };
            if let Some(copy) = &run.copy { run.bytes = copy.written() }
            let item = &items[place];
            let size = run.size.or(item.size);
            let speed = run.pace.speed(run.bytes, now);
            let minutes = size.and_then(|size| run.pace.minutes((size - run.bytes).max(0)));
            if (item.speed, item.minutes_left, item.bytes, item.size) == (speed, minutes, run.bytes, size) { continue }
            let item = &mut Arc::make_mut(&mut items)[place];
            (item.speed, item.minutes_left, item.bytes, item.size) = (speed, minutes, run.bytes, size);
        }
        if !self.items.peek_with(|before| Arc::ptr_eq(before, &items)) {
            self.items.set(items);
            self.look_at_sign();
        }
    }

    fn stop_for_room(&'static self) {
        // Those that wait would only fill the rest.
        for id in self.ids(Download::is_moving) {
            self.halt(id);
            self.change(id, |item| (item.state, item.lacks_room) = (full(), Some(true)));
        }
    }

    /// Whether there is room for this one beside those that run. One whose size nobody knows gets its chance.
    fn fits(&self, item: &Download) -> bool {
        let (free, Some(size)) = (self.free.peek(), item.size) else { return true };
        if free <= 0 { return true }
        let others: i64 = self.items.peek_with(|items| {
            items.iter().filter(|one| one.state == DownloadState::Running && one.id != item.id).map(Download::missing).sum()
        });
        size - item.bytes + others + self.spare.peek() < free
    }

    /// Those that stopped for lack of room go on when there is enough again, the first one first.
    pub async fn measure_and_go_on(&'static self) {
        self.measure().await;
        // A little more than it takes, or one would start and stop in turns.
        let mut left = self.free.peek() - self.spare.peek() - self.promised() - (1 << 30);
        let lacking: Vec<(DownloadId, i64)> = self.items.peek_with(|items| {
            items.iter().rev().filter(|item| item.lacks_room == Some(true) && item.state.is_failed())
                .map(|item| (item.id, if item.size.is_none() { 2 << 30 } else { item.missing() })).collect()
        });
        for (id, need) in lacking {
            if need >= left { continue }
            left -= need;
            self.resume(id);
        }
    }

    // Subtitles

    fn fetch_subtitles(&'static self, id: DownloadId) {
        let Some(origin) = self.look(id, |item| item.origin.clone()) else { return };
        if origin.asks_subtitles.is_empty() && origin.offered.is_empty() || !self.asking.borrow_mut().insert(id) { return }
        spawn(async move {
            let source = DownloadSubtitles { folder: self.folder.clone(), ask: self.unkept.clone() };
            let found = source.fetch(id, &origin, || self.look(id, |_| ()).is_some()).await;
            self.asking.borrow_mut().remove(&id);
            let Some(found) = found else { return };
            self.change(id, |item| {
                item.subtitles.extend(found.kept);
                (item.origin.offered, item.origin.asks_subtitles) = (found.missed, found.unanswered);
            });
        });
    }

    // The connection

    /// Nothing is said before the system has answered.
    fn may_use_torrents(&self) -> bool { !self.is_only_wifi() || self.net.get().is_some_and(|net| !net.is_dear) }

    /// On the Mac the system holds a link back by itself. Here PPlay does, as soon as it knows.
    fn may_use_links(&self) -> bool { !self.is_only_wifi() || self.net.get().is_none_or(|net| !net.is_dear) }

    /// Only while something is on its way.
    fn follow_connection(&'static self) {
        if !self.any(Download::is_moving) {
            if self.connection.take().is_some() { self.net.set(None) }
            self.uses_mobile_once.set(false);
            return self.look_at_hold();
        }
        if self.connection.borrow().is_some() || !self.asks_the_system.get() { return }
        *self.connection.borrow_mut() = Some(Effect::new(move || {
            // Another device's mobile data counts as well.
            let now = net::connection();
            // Not at once, because this can be in the middle of something.
            spawn(async move { if self.connection.borrow().is_some() { self.connect(!now.is_offline, now.is_expensive) } });
        }));
    }

    pub fn connect(&'static self, is_there: bool, is_dear: bool) {
        let net = Net { is_there, is_dear };
        if self.net.replace(Some(net)) == Some(net) { return }
        self.look_at_hold();
        if is_dear && self.is_only_wifi() {
            for id in self.ids(|item| item.state == DownloadState::Running) {
                self.halt(id);
                self.change(id, |item| item.state = DownloadState::Waiting);
            }
        }
        self.pump();
    }

    fn look_at_hold(&self) {
        self.hold.set(match self.net.get() {
            Some(net) if !net.is_there => Some(Hold::Connection),
            Some(net) if net.is_dear && self.is_only_wifi() => Some(Hold::Wifi),
            _ => None,
        });
    }

    // Storage

    pub(super) fn any(&self, is_one: impl Fn(&Download) -> bool) -> bool { self.items.peek_with(|items| items.iter().any(is_one)) }
    pub(super) fn ids(&self, is_one: impl Fn(&Download) -> bool) -> Vec<DownloadId> {
        self.items.peek_with(|items| items.iter().filter(|item| is_one(item)).map(|item| item.id).collect())
    }
    fn look<T>(&self, id: DownloadId, look: impl FnOnce(&Download) -> T) -> Option<T> { self.items.peek_with(|items| items.iter().find(|item| item.id == id).map(look)) }

    fn edit<T>(&self, edit: impl FnOnce(&mut Vec<Download>) -> T) -> T {
        let value = self.items.update(|items| edit(Arc::make_mut(items)));
        self.look_at_sign();
        value
    }

    fn change(&self, id: DownloadId, edit: impl FnOnce(&mut Download)) {
        let Some((place, before)) = self.items.peek_with(|items| items.iter().position(|item| item.id == id).map(|place| (place, items[place].clone()))) else { return };
        let mut item = before.clone();
        edit(&mut item);
        if item == before { return }
        self.edit(|items| items[place] = item);
        self.save();
    }

    fn save(&self) { if self.has_loaded.get() { self.folder.save(self.items.peek()) } }

    /// Waits until the list is saved.
    pub fn flush(&self) { self.folder.flush() }

    pub async fn measure(&self) {
        let (folder, room) = (self.folder.path().to_owned(), self.room.clone());
        self.free.set(blocking(move || room(&folder)).await);
    }

    /// All that fits on the device, for the line on the page.
    pub async fn capacity(&self) -> Option<i64> { let folder = self.folder.path().to_owned(); blocking(move || DownloadFolder::capacity(&folder)).await }

    /// For looking at the pages. None of these is on the device.
    #[cfg(debug_assertions)]
    pub fn pretend(&self, items: Vec<Download>) { self.edit(|all| *all = items) }
}

fn full() -> DownloadState { DownloadState::Failed(DownloadProblem::NoRoom.to_string()) }

/// The engine hears when a run has ended, however it does.
struct Seat { torrents: Rc<dyn TorrentLoads>, number: u64 }
impl Drop for Seat { fn drop(&mut self) { self.torrents.close(self.number) } }

struct Ear { downloads: &'static Downloads, id: DownloadId }

impl DownloadEar for Ear {
    fn title(&self) -> Option<TitleRef> { self.downloads.look(self.id, |item| item.title.clone()) }
    fn watches(&self, before: Vec<Episode>) { self.downloads.watches(self.id, &before) }
    fn watched(&self) { self.downloads.watched(self.id) }
    fn keep(&self, place: f64) { self.downloads.keep(place, self.id) }
    fn ahead(&self) -> usize { Downloads::AHEAD }
}

/// What the viewer set, under the names that the Mac has for it.
struct Kept;

impl Kept {
    const ONLY_WIFI: &str = "DownloadsOnlyWiFi";
    const AHEAD: &str = "DownloadsAhead";
    const SPARE: &str = "DownloadsSpare";
    const SMALLER: &str = "DownloadsSmaller";

    fn only_wifi() -> bool { pplay_base::untracked(|| Settings::bool(Kept::ONLY_WIFI)).unwrap_or(true) }
    fn keeps_ahead() -> bool { pplay_base::untracked(|| Settings::bool(Kept::AHEAD)).unwrap_or(false) }
    fn spare() -> i64 { pplay_base::untracked(|| Settings::int(Kept::SPARE)).unwrap_or(5 << 30) }
    fn takes_smaller() -> bool { pplay_base::untracked(|| Settings::bool(Kept::SMALLER)).unwrap_or(false) }
}
