//! What films need of the computer: a player in the window, the engine for torrents, Windows' own controls for what plays, and that nothing goes to sleep meanwhile.
//! What `SystemPlayback.swift` asks of a Mac is here too.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use pplay_base::net::{Ask, fetch};
use pplay_logic::downloads::{AwayWork, DownloadError, DownloadProblem, Downloads, TorrentCopy, TorrentFilm, TorrentLoads};
use pplay_logic::platform::Later;
use pplay_logic::player::look::SoundOutput;
use pplay_logic::player::{
    Battery, FilmDevice, FilmMaker, FilmTorrents, FoundTorrent, InfoRow, MakePlayer, MediaKey, MediaState, PictureFormat, SystemPlayback, TorrentActivity, use_device, use_films,
};
use pplay_torrents::{CopyProblem, FileCopy, Magnet, Player, TorrentEngine, TorrentProblem, TorrentSource};
use pplay_window::{Awake, Event, Media};
use rustc_hash::FxHashMap;

use crate::prelude::*;

/// Tells the logic how films are made here. Call it once, before any page is there.
pub(super) fn prepare_films(player: MakePlayer) {
    let device = ThisComputer::shared();
    use_device(device);
    use_films(FilmMaker::new(player, Rc::new(Torrents::default())));
    Downloads::shared().set_torrents(Rc::new(Torrents::default()));
    spawn(blocking(|| { FORMATS.get_or_init(pplay_player::picture_formats); }));
    AwayWork::shared().set_stays_awake(|on| ThisComputer::shared().downloads(on));
}

/// What pictures of a film can be saved as. Windows has to be asked, and may have to try, so nobody waits for it.
static FORMATS: OnceLock<Vec<PictureFormat>> = OnceLock::new();

/// This computer, as a film sees it.
struct ThisComputer {
    film_plays: Cell<bool>,
    downloads: Cell<bool>,
    awake: Cell<Awake>,
    output: Cell<Option<SoundOutput>>,
    /// Hears when the sound goes somewhere else.
    #[cfg(windows)]
    watch: RefCell<Option<pplay_sound::windows::KindWatch>>,
    /// The picture beside the volume, and where it is from.
    art: RefCell<Option<(Url, Arc<[u8]>)>>,
    asked: RefCell<Option<Url>>,
    fetching: TaskSlot,
    told: RefCell<MediaState>,
}

pplay_base::shared!(ThisComputer);

impl ThisComputer {
    fn new() -> ThisComputer {
        ThisComputer {
            film_plays: Cell::new(false), downloads: Cell::new(false), awake: Cell::default(), output: Cell::new(None),
            #[cfg(windows)]
            watch: RefCell::default(),
            art: RefCell::default(), asked: RefCell::default(), fetching: TaskSlot::new(), told: RefCell::new(MediaState::Stopped),
        }
    }

    fn downloads(&self, on: bool) { self.downloads.set(on); self.keep_awake() }
    fn keep_awake(&self) {
        let wanted = if self.film_plays.get() { Awake::Screen } else if self.downloads.get() { Awake::Computer } else { Awake::Nothing };
        if self.awake.replace(wanted) != wanted { pplay_window::stay_awake(wanted) }
    }

    fn ask_output(&self) -> SoundOutput {
        #[cfg(windows)]
        {
            use pplay_sound::{Kind, windows::{current_kind, watch_kind}};
            if self.watch.borrow().is_none() {
                let door = pplay_base::exec::Door::new();
                // It calls on a thread of Windows'.
                self.watch.replace(watch_kind(move || door.send(|| { ThisComputer::shared().output.set(None); SystemPlayback::sound_moved() })));
            }
            match current_kind() {
                Kind::Speakers => SoundOutput::Speakers, Kind::Bluetooth => SoundOutput::Bluetooth, Kind::Wired => SoundOutput::Wired, Kind::Screen => SoundOutput::Screen,
            }
        }
        #[cfg(not(windows))]
        SoundOutput::Speakers
    }

    fn tell(&self) {
        let Some(window) = MainWindow::shared().window() else { return };
        let state = self.told.borrow().clone();
        let media = match state {
            MediaState::Stopped => None,
            // Windows keeps what it shows until the next film says something.
            MediaState::Held => return,
            MediaState::Film(film) => Some(Media {
                title: film.title, detail: film.detail.unwrap_or_default(), picture: self.art.borrow().as_ref().filter(|art| film.art.as_ref() == Some(&art.0)).map(|art| art.1.clone()),
                is_playing: film.is_moving, time: film.time, length: film.duration, speed: film.speed, has_next: film.has_next, has_previous: false,
            }),
        };
        window.set_media(media);
    }

    fn fetch_art(&'static self, art: Option<Url>) {
        if *self.asked.borrow() == art { return }
        self.asked.replace(art.clone());
        self.fetching.cancel();
        let Some(art) = art.filter(|art| matches!(art.scheme(), "http" | "https")) else { return };
        self.fetching.start(async move {
            let Ok(answer) = fetch(Ask::get(art.clone())).await else { return };
            // Windows reads nothing else for this.
            let is_known = answer.body.starts_with(&[0xff, 0xd8]) || answer.body.starts_with(b"\x89PNG");
            if !answer.is_ok() || !is_known { return }
            self.art.replace(Some((art, Arc::from(&answer.body[..]))));
            self.tell();
        });
    }
}

impl FilmDevice for ThisComputer {
    fn stay_awake(&self, on: bool) { self.film_plays.set(on); self.keep_awake() }
    fn sound_output(&self) -> SoundOutput {
        // Windows takes a moment for its answer, and says by itself when it is another one.
        if let Some(known) = self.output.get() { return known }
        let now = self.ask_output();
        self.output.set(Some(now));
        now
    }
    fn show_playing(&self, state: &MediaState) {
        self.told.replace(state.clone());
        match state { MediaState::Film(film) => ThisComputer::shared().fetch_art(film.art.clone()), MediaState::Stopped => { self.asked.replace(None); self.art.replace(None); } MediaState::Held => {} }
        self.tell();
    }
    fn picture_formats(&self) -> &'static [PictureFormat] { FORMATS.get().map_or(&[PictureFormat::Png], Vec::as_slice) }
    fn battery(&self) -> Option<Battery> { let system = pplay_window::system(); system.battery.map(|level| Battery { level, is_charging: !system.on_battery }) }
    fn saves_power(&self) -> bool { pplay_window::system().saves_energy }
    fn memory(&self) -> Option<u64> { pplay_player::memory::taken() }
}

/// What the media keys, headphones and Windows' own controls do with a film. False for everything else.
pub(super) fn film_hears(event: &Event) -> bool {
    let key = match event {
        Event::KeyDown { key: Key::Play, .. } => MediaKey::Play,
        Event::KeyDown { key: Key::Pause | Key::Stop, .. } => MediaKey::Pause,
        Event::KeyDown { key: Key::PlayPause, .. } => MediaKey::Toggle,
        Event::KeyDown { key: Key::Next, .. } => MediaKey::Next,
        Event::PlayFrom(place) => MediaKey::MoveTo(*place),
        Event::Sleeping(is_going) => { if *is_going { SystemPlayback::sleeps() } else { SystemPlayback::wakes() } return false }
        _ => return false,
    };
    SystemPlayback::pressed(key)
}

/// The engine for torrents, for players and downloads. Each has a number here, and a name there.
#[derive(Default)]
struct Torrents { players: RefCell<FxHashMap<u64, Player>> }

impl Torrents {
    fn name(&self, number: u64) -> Player { *self.players.borrow_mut().entry(number).or_insert_with(Player::new) }
    fn leave(&self, number: u64) -> Option<pplay_torrents::Later<()>> { let player = self.players.borrow_mut().remove(&number)?; Some(TorrentEngine::shared().close(player)) }
}

impl FilmTorrents for Torrents {
    fn open(&self, magnet: &Magnet, player: u64) -> Later<Result<FoundTorrent, String>> {
        let found = TorrentEngine::shared().open(magnet, self.name(player));
        Box::pin(async move { found.await.map(|found| FoundTorrent { videos: found.videos, chosen: found.chosen, folder: found.folder }).map_err(|problem| problem.to_string()) })
    }
    fn close(&self, player: u64) -> Later<()> { self.leave(player).unwrap_or_else(|| Box::pin(async {})) }
    fn answers(&self) -> Later<bool> { TorrentEngine::shared().answers() }
    fn activity(&self, magnet: &Magnet) -> Later<Option<TorrentActivity>> {
        let asked = TorrentEngine::shared().activity(magnet);
        Box::pin(async move {
            let now = asked.await?;
            Some(TorrentActivity { words: now.words(), rows: now.rows().into_iter().map(|(name, value)| InfoRow::new(name, value)).collect(), error: now.error })
        })
    }
}

impl TorrentLoads for Torrents {
    fn open(&self, magnet: &Magnet, run: u64) -> Later<Result<TorrentFilm, DownloadError>> {
        let found = TorrentEngine::shared().open(magnet, self.name(run));
        Box::pin(async move {
            let refused = |problem: TorrentProblem| match problem {
                TorrentProblem::Silent(problem) => DownloadError::Net(problem),
                problem => DownloadError::Torrent { passes: problem == TorrentProblem::Nobody, words: problem.to_string() },
            };
            let found = found.await.map_err(refused)?;
            let film = found.chosen.as_ref().or_else(|| found.videos.iter().max_by_key(|video| video.length)).ok_or_else(|| refused(TorrentProblem::NoVideo))?;
            Ok(TorrentFilm { name: film.name.clone(), length: film.length, link: found.link(film) })
        })
    }
    fn close(&self, run: u64) { drop(self.leave(run)) }
    fn answers(&self) -> Later<bool> { TorrentEngine::shared().answers() }
    fn copy(&self, to: PathBuf) -> Rc<dyn TorrentCopy> { Rc::new(Copies(FileCopy::new(to))) }
}

struct Copies(FileCopy);

impl TorrentCopy for Copies {
    fn written(&self) -> i64 { self.0.written() as i64 }
    fn run(&self, film: &TorrentFilm) -> Later<Result<(), DownloadError>> {
        let (copy, from, length) = (self.0.clone(), film.link.clone(), film.length.max(0) as u64);
        Box::pin(async move {
            copy.run(from, length).await.map_err(|problem| match problem {
                CopyProblem::Refused(status) => DownloadProblem::Refused(status.into()).into(),
                CopyProblem::CutShort => DownloadProblem::CutShort.into(),
                CopyProblem::Net(problem) => DownloadError::Net(problem),
                CopyProblem::Disk(problem) => DownloadError::Disk(problem.to_string()),
            })
        })
    }
}
