//! A source while it plays: what the player gets, and the core's ear to it.

use super::{Core, CoreCommand, Episode, Phase, Playback, Refused, Resolved, Source, WatchLog};
use crate::player::{PlaybackSettings, PlayerItem, PlayerReport, PlayerSubtitle, Resume};
use crate::shell::TitleRef;
use crate::title::OpenedFile;
use crate::torrents::TorrentFile;
use pplay_base::{clock, tr};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What a film on this device wants to hear while it plays. The downloads give one to [`Watching::start_download`].
pub trait DownloadEar {
    /// The title it is of.
    fn title(&self) -> Option<TitleRef>;
    /// The viewer is at it, and these episodes come next.
    fn watches(&self, before: Vec<Episode>);
    /// It was seen to its end.
    fn watched(&self);
    /// Where it was left, for a title that the core doesn't know.
    fn keep(&self, place: f64);
    /// How many episodes there should be ready.
    fn ahead(&self) -> usize;
}

pub struct Watching {
    pub item: PlayerItem,
    pub source: String,
    core: &'static Core,
    log: RefCell<WatchLog>,
    paused: Cell<bool>,
    /// The core lets go of a film at its end, because only then does it move on to the next episode.
    is_open: Cell<bool>,
    closed: Cell<bool>,
    /// The torrent's video that belongs to the source. Add-ons sometimes give the wrong number.
    file: Cell<Option<i64>>,
    is_other_video: Cell<bool>,
    download: Option<Rc<dyn DownloadEar>>,
    /// Under which name `OpenedFile` keeps what is in it.
    key: Option<String>,
    place: Cell<f64>,
    /// Where its credits begin, if that is known for certain.
    credits: Cell<Option<f64>>,
    /// Where the core had it, a little earlier.
    pub kept: f64,
    /// Where the film is, once it has been there, or was to start by hand. Whatever takes its place goes on from here.
    reached: Cell<Option<f64>>,
    is_seen: Cell<bool>,
    has_asked_ahead: Cell<bool>,
}

thread_local! {
    static CURRENT: RefCell<Weak<Watching>> = const { RefCell::new(Weak::new()) };
    static IS_STARTING: Cell<bool> = const { Cell::new(false) };
}

/// Lets others start again, also when whoever waited for this one gave up.
struct Starting;
impl Drop for Starting { fn drop(&mut self) { IS_STARTING.set(false) } }

impl Watching {
    /// The one that is on screen, for when the app is left.
    pub fn current() -> Option<Rc<Watching>> { CURRENT.with_borrow(Weak::upgrade) }

    pub fn reached(&self) -> Option<f64> { self.reached.get() }

    /// Tells the core to play the source, and gives back what to hand to the player. `None` while another one is starting.
    /// - `place`: where exactly it starts, instead of a little before where the core says that the viewer had stopped.
    pub async fn start(source: &Source, place: Option<f64>, core: &'static Core) -> Result<Option<Rc<Watching>>, Refused> {
        let open = Watching::item(CoreCommand::Play { source: source.id.clone() }, core);
        Watching::begin(&source.id, place, core, Some(OpenedFile::key_of(source)), None, open).await
    }

    /// The same for a source that was found earlier, and is no longer on screen.
    pub async fn start_resolved(resolved: &Resolved, place: Option<f64>, core: &'static Core) -> Result<Option<Rc<Watching>>, Refused> {
        let source = &resolved.playback.source;
        let open = Watching::item(CoreCommand::PlaySaved { source: source.clone(), saved: resolved.saved.clone() }, core);
        Watching::begin(source, place, core, Some(OpenedFile::key(resolved.file.as_deref(), resolved.size, source)), None, open).await
    }

    async fn item(command: CoreCommand, core: &'static Core) -> Result<PlayerItem, Refused> {
        core.run(command).await?;
        core.playback.peek().and_then(|playback| PlayerItem::of(&playback)).ok_or_else(|| {
            core.send(CoreCommand::ClosePlayer {});
            Refused(tr!("This source has no address that PPlay can play."))
        })
    }

    /// The same for a film that is on this device. It also plays when the core has nothing to say about it.
    /// - `item`: what the downloads have of it. `None` if it is there no longer.
    /// - `source`, `saved`: as the core called the source that it came from.
    pub async fn start_download(ear: Rc<dyn DownloadEar>, item: Option<PlayerItem>, source: &str, saved: &str, place: Option<f64>, core: &'static Core)
        -> Result<Option<Rc<Watching>>, Refused> {
        let open = async {
            let Some(mut item) = item else { return Err(Refused(tr!("This download is no longer on this device."))) };
            if core.phase.peek() == Phase::Ready
                && core.run(CoreCommand::PlaySaved { source: source.to_owned(), saved: saved.to_owned() }).await.is_ok()
                && let Some(start) = core.playback.peek_with(|playback| playback.as_ref().map(|playback| playback.start)) && start > 0.0 {
                item.start = start;
            }
            Ok(item)
        };
        Watching::begin(source, place, core, None, Some(ear), open).await
    }

    async fn begin(source: &str, place: Option<f64>, core: &'static Core, key: Option<String>, download: Option<Rc<dyn DownloadEar>>,
                   open: impl Future<Output = Result<PlayerItem, Refused>>) -> Result<Option<Rc<Watching>>, Refused> {
        if IS_STARTING.replace(true) { return Ok(None) }
        let _starting = Starting;
        let last = Watching::current().filter(|last| !last.closed.get());
        if let Some(last) = &last { last.close() }
        let mut item = match open.await {
            Ok(item) => item,
            Err(problem) => {
                // It still plays, in the small window.
                if let Some(last) = last { last.closed.set(false) }
                return Err(problem);
            }
        };
        let kept = Resume::earlier(item.start, PlaybackSettings::goes_back());
        item.start = place.unwrap_or(kept);
        let watching = Rc::new(Watching {
            place: Cell::new(item.start), item, source: source.to_owned(), core,
            // On from where the core has the film it would take everything for watched.
            log: RefCell::new(WatchLog::new(kept, false)),
            paused: Cell::new(false),
            is_open: Cell::new(true),
            closed: Cell::new(false),
            file: Cell::new(None),
            is_other_video: Cell::new(false),
            download,
            key,
            credits: Cell::new(None),
            kept,
            reached: Cell::new(place),
            is_seen: Cell::new(false),
            has_asked_ahead: Cell::new(false),
        });
        CURRENT.set(Rc::downgrade(&watching));
        Ok(Some(watching))
    }

    pub fn report(&self, report: PlayerReport) {
        match report {
            PlayerReport::Paused(paused) => self.paused.set(paused),
            PlayerReport::Credits(start) => self.credits.set(start),
            PlayerReport::Moved { to, of } => self.place.set(if WatchLog::are_credits(to, of, self.credits.get()) { 0.0 } else { to }),
            _ => {}
        }
        self.follow(&report);
        if self.closed.get() || self.is_other_video.get() { return }
        match report {
            PlayerReport::Moved { to, of } if of > 0.0 => self.reached.set(Some(to)),
            PlayerReport::Ended => self.reached.set(None),
            PlayerReport::Learned(file) => {
                if let Some(key) = &self.key { OpenedFile::keep(&file, key) }
                return;
            }
            _ => {}
        }
        if !self.is_open.get() {
            // Played again after the end, or gone back from the credits.
            let PlayerReport::Moved { to, of } = report else { return };
            if self.paused.get() && WatchLog::are_credits(to, of, self.credits.get()) { return }
            self.core.send(CoreCommand::Play { source: self.source.clone() });
            let mut log = WatchLog::new(0.0, self.paused.get());
            log.commands(&PlayerReport::Credits(self.credits.get()), clock::now());
            *self.log.borrow_mut() = log;
            self.is_open.set(true);
        }
        let commands = self.log.borrow_mut().commands(&report, clock::now());
        self.send(commands);
        if report == PlayerReport::Ended { self.let_go() }
    }

    /// What a film from the device means for the other episodes there.
    fn follow(&self, report: &PlayerReport) {
        let Some(download) = self.download.as_ref().filter(|_| !self.closed.get()) else { return };
        let (place, length) = match *report {
            PlayerReport::Ended => return self.is_seen.set(true),
            PlayerReport::Moved { to, of } if of > 0.0 => (to, of),
            _ => return,
        };
        self.is_seen.set(WatchLog::are_credits(place, length, self.credits.get()));
        // Not for one that was only opened by mistake. By then the core knows the episodes too.
        if self.has_asked_ahead.get() || !(place - self.item.start > 60.0 || self.is_seen.get()) { return }
        let Some(TitleRef { id, video: Some(video), .. }) = download.title() else { return };
        let Some(open) = self.core.title.peek().filter(|open| open.id == id) else { return };
        let Some(details) = &open.details else { return };
        self.has_asked_ahead.set(true);
        download.watches(details.episodes_after(&video, download.ahead()));
    }

    /// The torrent's video that is about to play. Another one than the source's is something else, so it doesn't count.
    pub fn plays(&self, video: &TorrentFile) {
        if self.file.get().is_none() { self.file.set(Some(video.index)) }
        self.is_other_video.set(self.file.get() != Some(video.index));
        if self.is_other_video.get() { self.let_go() }
    }

    /// The app went off screen, and may never come back. Whoever leaves during the credits has seen the film.
    pub fn left(&self) { if self.paused.get() && self.log.borrow().is_in_credits() { self.let_go() } }

    pub fn close(&self) {
        self.let_go();
        if let Some(download) = &self.download && !self.closed.get() && self.is_seen.get() { download.watched() }
        self.closed.set(true);
    }

    fn let_go(&self) {
        if !self.is_open.replace(false) { return }
        if let Some(download) = &self.download {
            // The core only remembers titles that it knows.
            let is_kept =
                self.core.playback.peek_with(|playback| playback.as_ref().is_some_and(|playback| playback.source == self.source && playback.start > 0.0));
            download.keep(if is_kept { 0.0 } else { self.place.get() });
        }
        let commands = self.log.borrow_mut().close();
        self.send(commands);
    }

    fn send(&self, commands: Vec<CoreCommand>) { for command in commands { self.core.send(command) } }
}

/// The subtitles that add-ons found for what plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoundSubtitles {
    pub subtitles: Vec<PlayerSubtitle>,
    /// Some add-ons haven't answered yet.
    pub is_seeking: bool,
}

impl FoundSubtitles {
    pub fn of(playback: &Playback) -> FoundSubtitles {
        FoundSubtitles {
            subtitles: playback.subtitles.iter().filter(|one| one.addon.is_some()).filter_map(PlayerSubtitle::of).collect(),
            is_seeking: playback.seeks_subtitles,
        }
    }
}

impl Playback {
    /// "Name, S1 E2: Title", with what is known of it.
    pub fn title(&self) -> Option<String> {
        let name = self.name.as_ref()?;
        let number = self.season.zip(self.episode).map(|(season, episode)| format!("S{season} E{episode}"));
        // What plays is shown outside of PPlay too.
        let episode = self.episode_name.as_ref().filter(|_| number.is_none() || !PlaybackSettings::hides_spoilers());
        Some(match (number, episode) {
            (None, None) => name.clone(),
            (None, Some(episode)) if episode.is_empty() => name.clone(),
            (Some(number), None) => format!("{name}, {number}"),
            (None, Some(episode)) => format!("{name}, {episode}"),
            (Some(number), Some(episode)) => format!("{name}, {number}: {episode}"),
        })
    }
}
