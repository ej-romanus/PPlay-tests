//! The film on the screen: what shows of it, and what the viewer does with it.

mod links;
mod picture;
mod reports;
mod subtitles;
#[cfg(test)]
pub(crate) mod stand_in;
#[cfg(test)]
mod tests;

use super::device::device;
use super::look::{LatePictures, PictureState, SoundOutput, SoundSettings, SubtitleSettings};
use super::tracks::{FoundSubtitle, KeptDelay, LendsSubtitles, SubtitleFitter, SubtitleMatch, TrackWishes};
use super::{
    BatteryUse, Chapter, Clock, Dragging, FilmTorrents, FilmView, FoundTorrent, LockScreen, PictureFormat, PictureLook, PlaybackInfo, PlaybackFailure, PlayerBackend,
    PlayerChoices, PlayerEvent, PlayerItem, PlayerLog, PlayerReport, PlayerSubtitle, PlayerTrack, SmallWindow, Stall, Stopwatch, SystemPlayback, TelevisionProblem,
    TelevisionWays, TorrentActivity, uptime,
};
use crate::core::Url;
use crate::platform::Later;
use crate::title::OpenedFile;
use crate::torrents::{Magnet, TorrentFile};
use pplay_base::exec::{self, Receiver, TaskSlot, spawn};
use pplay_base::{Signal, clock, places, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Phase { Opening, Ready, Ended, Failed(String) }

pub use super::touch::Trouble;

/// What someone around the player does when something happens, or answers.
pub struct Ear<F: ?Sized>(RefCell<Option<Rc<F>>>);

impl<F: ?Sized> Default for Ear<F> { fn default() -> Self { Ear(RefCell::new(None)) } }

impl<F: ?Sized> Ear<F> {
    pub fn set(&self, act: Rc<F>) { self.0.replace(Some(act)); }
    pub fn clear(&self) { self.0.replace(None); }
    /// A copy, so that it can set another one while it runs.
    pub fn get(&self) -> Option<Rc<F>> { self.0.borrow().clone() }
    pub fn is_set(&self) -> bool { self.0.borrow().is_some() }
}

/// Makes a player that nobody else has.
pub type MakePlayer = Rc<dyn Fn() -> Rc<dyn PlayerBackend>>;

/// Everything that a film is made with besides itself.
#[derive(Clone)]
pub struct FilmMaker {
    pub player: MakePlayer,
    pub torrents: Rc<dyn FilmTorrents>,
    /// How long a link may stay silent before something is done about it.
    pub patience: Duration,
}

impl FilmMaker {
    pub fn new(player: MakePlayer, torrents: Rc<dyn FilmTorrents>) -> FilmMaker { FilmMaker { player, torrents, patience: Duration::from_secs(10) } }
}

/// Holds what the screen shows, and passes what the viewer does on to the player. The window's thread only.
pub struct PlayerModel {
    me: Weak<PlayerModel>,

    pub item: Signal<PlayerItem>,
    pub phase: Signal<Phase>,
    /// The link failed only because its server couldn't prove who it is.
    pub server_is_unknown: Signal<bool>,
    pub paused: Signal<bool>,
    pub buffering: Signal<bool>,
    /// The film has been opened and its first picture is on screen.
    pub showing: Signal<bool>,
    /// The film was moved, and hasn't shown its new place yet.
    pub is_landing: Signal<bool>,
    pub time: Signal<f64>,
    pub duration: Signal<f64>,
    pub buffered: Signal<f64>,
    pub audio: Signal<Vec<PlayerTrack>>,
    pub subtitles: Signal<Vec<PlayerTrack>>,
    pub chapters: Signal<Vec<Chapter>>,
    pub choices: Signal<PlayerChoices>,
    pub small_window: Signal<SmallWindow>,
    /// What the sound goes to in the network, and whether the picture is there too.
    pub air_play_name: Signal<Option<String>>,
    pub on_television: Signal<bool>,
    /// What there is to try when nothing is seen or heard there.
    pub television_ways: Signal<TelevisionWays>,
    /// Why the film is on this screen again, or never left it. Nobody says it until a film can go to a television.
    pub television_problem: Signal<Option<TelevisionProblem>>,
    /// Something to know about this film, for a few seconds.
    pub notice: Signal<Option<String>>,
    /// What the button for `undo_notice` says. Empty without one.
    pub notice_button: Signal<String>,
    /// Takes back what the notice tells of, or does what it offers, if that is possible.
    undo_notice: RefCell<Option<Rc<dyn Fn()>>>,
    /// Where the film is.
    pub picture: Signal<Option<FilmView>>,
    /// How wide the picture is for its height.
    pub shape: Signal<f64>,
    /// Only kept up to date while something calls `refresh_info()`.
    pub info: Signal<Option<PlaybackInfo>>,
    /// Where the line is that divides the film as it was made from the film as it is shown, while the viewer compares.
    pub split: Signal<Option<f64>>,
    /// The film comes too slowly, or not at all any more, and connecting again didn't help. Goes away by itself.
    pub trouble: Signal<Option<Trouble>>,
    /// Starts over at its end, again and again.
    pub repeats: Signal<bool>,
    /// Quarter turns of the picture against the clock, from 0 to 3.
    pub turns: Signal<i64>,
    /// What became of the picture options.
    pub picture_state: Signal<PictureState>,
    /// What the sound comes out of, whose settings are in `choices`.
    pub sound_output: Signal<SoundOutput>,
    /// A line of ours stands in for the subtitles while the viewer moves it.
    pub moves_subtitles: Signal<bool>,
    covers_subtitles: Cell<bool>,
    /// The torrent's videos, and whether the viewer is choosing one.
    pub videos: Signal<Vec<TorrentFile>>,
    pub chooses_video: Signal<bool>,
    /// Only kept up to date while something calls `refresh_activity()` or `refresh_info()`.
    pub activity: Signal<Option<TorrentActivity>>,
    /// Nothing comes in from the internet, so no source would work now. The film opens by itself as soon as something does.
    nothing_comes: Signal<bool>,
    /// This computer has no connection.
    is_offline: Signal<bool>,

    /// False when the sleep timer waits for the end.
    pub may_repeat: Ear<dyn Fn() -> bool>,
    /// Called with the position and length whenever they are worth keeping.
    pub on_progress: Ear<dyn Fn(f64, f64)>,
    /// Whether anything comes in from the internet at all. Without it every failure is the source's.
    pub reaches: Ear<dyn Fn() -> Later<bool>>,
    pub on_report: Ear<dyn Fn(PlayerReport)>,
    /// Asks where the film came from for the same file once more, because some links run out. `None` if it has none.
    pub on_renew: Ear<dyn Fn() -> Later<Option<PlayerItem>>>,
    /// Called with the torrent's video that is about to play.
    pub on_video: Ear<dyn Fn(TorrentFile)>,
    /// Whether another source can take the place of this one, if nothing at all comes from its link.
    pub gives_way: Ear<dyn Fn() -> bool>,
    /// Called with the seconds, before the film moves.
    pub on_skip: Ear<dyn Fn(f64)>,
    /// The viewer brought these along, so they belong to every other source of this film too.
    pub on_add: Ear<dyn Fn(PlayerSubtitle)>,
    /// Someone used the media keys or the small window, which nothing on this screen hears of.
    pub on_touch: Ear<dyn Fn()>,
    /// What Windows says besides the title, and what its button for the next episode does.
    lock_screen: RefCell<LockScreen>,

    wait_notice: TaskSlot,
    notice_end: TaskSlot,
    /// A panel lies over the film, and nobody sees a notice below it.
    is_covered: Cell<bool>,
    said_at: Cell<Instant>,
    briefly: TaskSlot,
    /// Moves subtitle files to where the film's own lines are.
    pub fitter: Rc<SubtitleFitter>,
    stall: RefCell<Stall>,
    late_pictures: RefCell<LatePictures>,
    battery_use: RefCell<BatteryUse>,
    stall_watch: TaskSlot,
    trouble_end: TaskSlot,
    /// Set while the film waits for a new link.
    renewing: TaskSlot,
    /// Asks the add-on for the film's address of now, while the film stays open.
    relinking: TaskSlot,
    renewed: Cell<Option<Instant>>,
    /// The same for a link that came while the film stayed open. If it has to be opened again after all, that may bring another one.
    relinked: Cell<Option<Instant>>,
    /// The link failed while nobody was looking.
    renews_on_return: Cell<bool>,
    /// The same for a film that had shown, whose link then said nothing more.
    comes_back_on_return: Cell<bool>,
    /// Finds out whether anything comes in, and later whether that is over.
    reaching: TaskSlot,
    reached: Cell<Option<Instant>>,
    /// There has been a picture, so the link was good once.
    has_played: Cell<bool>,
    has_told: Cell<bool>,
    /// The viewer knows that this device has no hardware for the film. A new link doesn't change that.
    said_slowly: Cell<bool>,
    /// Runs until the link has had its time.
    giving: TaskSlot,
    /// Runs for a moment once the connection is back.
    back_online: TaskSlot,
    make: MakePlayer,
    /// What the film starts with, and what is kept of the viewer's choices.
    pub wishes: Rc<TrackWishes>,
    /// Add-ons found subtitles that nobody has looked at yet.
    has_new_subtitles: Cell<bool>,
    /// The numbers of subtitles that couldn't be fetched or read.
    missing: RefCell<FxHashSet<i64>>,
    /// What the internet has for this film, and how well each file goes with this copy of it. Empty until someone asked.
    online: RefCell<Vec<FoundSubtitle>>,
    matches: RefCell<FxHashMap<Url, SubtitleMatch>>,
    /// Where the film was when it had opened.
    ready_at: Cell<f64>,
    /// The second subtitles couldn't be fetched, and others took their place without a word.
    has_replaced_second: Cell<bool>,
    has_told_of_missing: Cell<bool>,
    /// The notice is about subtitles that aren't there, so it goes when some come.
    tells_of_missing: Cell<bool>,
    /// The delay that was kept for this title was looked at, and what it was used for.
    has_recalled_delay: Cell<bool>,
    recalled_delay: RefCell<Option<KeptDelay>>,
    /// A delay is set in many small steps, and only the last is worth keeping.
    keeping_delay: TaskSlot,
    has_delay_to_keep: Cell<bool>,
    /// The viewer added this file before the film had told of its tracks, so nobody knows its number yet.
    wants_added: RefCell<Option<Url>>,
    /// What was shown before others took its place for a while.
    lent_over: Cell<Option<i64>>,
    /// They were there when the film had to be opened again, and are still wanted.
    lends_again: Cell<bool>,
    torrents: Rc<dyn FilmTorrents>,
    id: u64,
    /// What the players get: the item, with the address of the torrent's video in it.
    film: RefCell<PlayerItem>,
    /// Set until the player has a torrent's address.
    finding: TaskSlot,
    is_finding: Cell<bool>,
    /// Ends once the engine has let go of this film's torrent.
    stopping: RefCell<Option<Receiver<()>>>,
    away: Cell<bool>,
    /// The computer went to sleep while a link was opening.
    plays_on_return: Cell<bool>,
    /// The torrent was stopped because nobody is there.
    asleep: Cell<bool>,
    backend: RefCell<Option<Rc<dyn PlayerBackend>>>,
    /// Which player that is, so what an earlier one still says doesn't count.
    backend_age: Cell<u64>,
    /// There has been a picture in this player, so it can play this film.
    has_shown: Cell<bool>,
    /// How often it opened the film again since then, after it had heard nothing more from the link.
    comebacks: Cell<u32>,
    has_read_settings: Cell<bool>,
    /// A television was chosen when the film couldn't move to it.
    moves_later: Cell<bool>,
    /// A film came back from the television while nobody could read why.
    told_later: Cell<Option<TelevisionProblem>>,
    system: RefCell<Option<Rc<SystemPlayback>>>,
    last_saved: Cell<f64>,
    /// Where the film last stopped before its end, and whether the player had paused by itself.
    cut_at: Cell<f64>,
    paused_by_itself: Cell<bool>,
    seeking_until: Cell<Option<Instant>>,
    /// Where the player was last asked to open the film, and whether the viewer has gone somewhere else since.
    launched_at: Cell<f64>,
    moved_since: Cell<bool>,
    lands_nearby: Cell<bool>,
    /// Runs while a link opens, which can stay silent for good.
    silence: TaskSlot,
    /// The link was asked once more, with a new connection.
    asked_again: Cell<bool>,
    /// The film waits for `start()`.
    is_preparing: Cell<bool>,
    patience: Duration,
    opened: Cell<Stopwatch>,
    skipped: Cell<Stopwatch>,
}

pub(super) fn since(then: Option<Instant>) -> Option<Duration> { then.map(|then| clock::now().saturating_duration_since(then)) }

/// The timer stays as it is for whoever looks at it.
fn timed(watch: &Cell<Stopwatch>, change: impl FnOnce(&mut Stopwatch)) -> Option<f64> {
    let mut now = watch.take();
    change(&mut now);
    let seconds = now.seconds();
    watch.set(now);
    seconds
}

thread_local! { static USUAL: RefCell<Option<FilmMaker>> = const { RefCell::new(None) }; }

/// What every film is made with from now on.
pub fn use_films(maker: FilmMaker) { USUAL.set(Some(maker)) }

impl PlayerModel {
    /// With the players that the app has.
    pub fn usual(item: PlayerItem, wishes: Rc<TrackWishes>) -> Rc<PlayerModel> {
        let maker = USUAL.with_borrow(Clone::clone).expect("the app says what films are made with");
        PlayerModel::new(item, &maker, wishes)
    }

    pub fn new(item: PlayerItem, maker: &FilmMaker, wishes: Rc<TrackWishes>) -> Rc<PlayerModel> {
        thread_local! { static LAST: Cell<u64> = const { Cell::new(0) }; }
        let id = LAST.get() + 1;
        LAST.set(id);
        Rc::new_cyclic(|me| PlayerModel {
            me: me.clone(),
            time: Signal::new(item.start), film: RefCell::new(item.clone()), item: Signal::new(item),
            phase: Signal::new(Phase::Opening), server_is_unknown: Signal::new(false), paused: Signal::new(false), buffering: Signal::new(false),
            showing: Signal::new(false), is_landing: Signal::new(false), duration: Signal::new(0.0), buffered: Signal::new(0.0),
            audio: Signal::new(vec![]), subtitles: Signal::new(vec![]), chapters: Signal::new(vec![]), choices: Signal::new(PlayerChoices::default()),
            small_window: Signal::new(SmallWindow::Ready), air_play_name: Signal::new(None), on_television: Signal::new(false),
            television_ways: Signal::new(TelevisionWays::default()), television_problem: Signal::new(None), notice: Signal::new(None),
            notice_button: Signal::new(String::new()), undo_notice: RefCell::default(), picture: Signal::new(None), shape: Signal::new(16.0 / 9.0),
            info: Signal::new(None), split: Signal::new(None), trouble: Signal::new(None), repeats: Signal::new(false), turns: Signal::new(0),
            picture_state: Signal::new(PictureState::Plain), sound_output: Signal::new(SoundOutput::Speakers), moves_subtitles: Signal::new(false),
            covers_subtitles: Cell::new(false), videos: Signal::new(vec![]), chooses_video: Signal::new(false), activity: Signal::new(None),
            nothing_comes: Signal::new(false), is_offline: Signal::new(false),
            may_repeat: Ear::default(), on_progress: Ear::default(), reaches: Ear::default(), on_report: Ear::default(), on_renew: Ear::default(),
            on_video: Ear::default(), gives_way: Ear::default(), on_skip: Ear::default(), on_add: Ear::default(), on_touch: Ear::default(),
            lock_screen: RefCell::default(), wait_notice: TaskSlot::new(), notice_end: TaskSlot::new(), is_covered: Cell::new(false),
            said_at: Cell::new(clock::now()), briefly: TaskSlot::new(), fitter: SubtitleFitter::new(), stall: RefCell::default(),
            late_pictures: RefCell::default(), battery_use: RefCell::default(), stall_watch: TaskSlot::new(), trouble_end: TaskSlot::new(),
            renewing: TaskSlot::new(), relinking: TaskSlot::new(), renewed: Cell::new(None), relinked: Cell::new(None), renews_on_return: Cell::new(false),
            comes_back_on_return: Cell::new(false), reaching: TaskSlot::new(), reached: Cell::new(None), has_played: Cell::new(false),
            has_told: Cell::new(false), said_slowly: Cell::new(false), giving: TaskSlot::new(), back_online: TaskSlot::new(), make: maker.player.clone(), wishes,
            has_new_subtitles: Cell::new(false), missing: RefCell::default(), online: RefCell::default(), matches: RefCell::default(), ready_at: Cell::new(0.0),
            has_replaced_second: Cell::new(false), has_told_of_missing: Cell::new(false), tells_of_missing: Cell::new(false),
            has_recalled_delay: Cell::new(false), recalled_delay: RefCell::default(), keeping_delay: TaskSlot::new(), has_delay_to_keep: Cell::new(false),
            wants_added: RefCell::default(), lent_over: Cell::new(None), lends_again: Cell::new(false), torrents: maker.torrents.clone(), id,
            finding: TaskSlot::new(), is_finding: Cell::new(false), stopping: RefCell::default(), away: Cell::new(false), plays_on_return: Cell::new(false),
            asleep: Cell::new(false), backend: RefCell::default(), backend_age: Cell::new(0), has_shown: Cell::new(false), comebacks: Cell::new(0),
            has_read_settings: Cell::new(false), moves_later: Cell::new(false), told_later: Cell::new(None), system: RefCell::default(),
            last_saved: Cell::new(-1.0), cut_at: Cell::new(-1.0), paused_by_itself: Cell::new(false), seeking_until: Cell::new(None),
            launched_at: Cell::new(0.0), moved_since: Cell::new(false), lands_nearby: Cell::new(false), silence: TaskSlot::new(), asked_again: Cell::new(false),
            is_preparing: Cell::new(false), patience: maker.patience, opened: Cell::default(), skipped: Cell::default(),
        })
    }

    fn backend(&self) -> Option<Rc<dyn PlayerBackend>> { self.backend.borrow().clone() }
    /// The player, if it is there.
    fn with_backend(&self, act: impl FnOnce(&dyn PlayerBackend)) { if let Some(backend) = self.backend() { act(&*backend) } }
    fn asks_backend(&self, ask: impl FnOnce(&dyn PlayerBackend) -> bool) -> bool { self.backend().is_some_and(|backend| ask(&*backend)) }
    fn is(&self, phase: &Phase) -> bool { self.phase.peek_with(|now| now == phase) }
    fn is_opening(&self) -> bool { self.is(&Phase::Opening) }
    fn is_ready_now(&self) -> bool { self.is(&Phase::Ready) }
    fn has_failed(&self) -> bool { self.phase.peek_with(|phase| matches!(phase, Phase::Failed(_))) }
    fn plays(&self) -> bool { self.choices.peek_with(|choices| choices.playing) }
    fn sets_playing(&self, on: bool) { if self.plays() != on { self.choices.update(|choices| choices.playing = on) } }
    fn is_torrent(&self) -> bool { self.item.peek_with(|item| item.magnet.is_some()) }
    fn in_small_window(&self) -> bool { self.small_window.peek() == SmallWindow::Open }
    fn report(&self, what: PlayerReport) { if let Some(hear) = self.on_report.get() { hear(what) } }
    fn tell_system(&self) { if let Some(system) = self.system() { system.update() } }
    fn system(&self) -> Option<Rc<SystemPlayback>> { self.system.borrow().clone() }
    fn is_started(&self) -> bool { self.system.borrow().is_some() }

    /// Whether the computer sleeps or is waking up.
    pub fn is_away(&self) -> bool { self.away.get() }
    pub fn lock_screen(&self) -> LockScreen { self.lock_screen.borrow().clone() }
    pub fn set_lock_screen(&self, next: LockScreen) {
        self.lock_screen.replace(next);
        self.tell_system();
    }
    /// Whether the notice has something to press.
    pub fn can_undo_notice(&self) -> bool { self.notice_button.with(|button| !button.is_empty()) }

    fn set_phase(&self, phase: Phase) {
        let goes_on = matches!(phase, Phase::Opening | Phase::Ready);
        self.phase.set(phase);
        self.stay_awake();
        if !goes_on { self.is_landing.set(false) }
    }

    pub fn set_chooses_video(&self, on: bool) {
        self.chooses_video.set(on);
        self.stay_awake();
    }

    // Start and stop

    pub fn start(&self) {
        let Some(me) = self.me.upgrade().filter(|_| !self.is_started()) else { return };
        let system = SystemPlayback::new(&me);
        self.system.replace(Some(system));
        self.read_settings();
        if self.is_preparing.get() { self.go_on() } else {
            self.take(Some((self.make)()));
            self.open();
        }
    }

    /// Opens the film without showing or playing any of it. `start()` goes on from there. Not for a torrent.
    pub fn prepare(&self) {
        if self.backend.borrow().is_some() || self.is_torrent() { return }
        self.is_preparing.set(true);
        self.read_settings();
        self.take(Some((self.make)()));
        self.open();
    }

    /// Not before the film is wanted, because it asks the system what the sound comes out of.
    fn read_settings(&self) {
        if self.has_read_settings.replace(true) { return }
        // Not before: a page may make players that nobody starts.
        if let Some(me) = self.me.upgrade() {
            let model = self.me.clone();
            self.wishes.tell(&me, move || if let Some(model) = model.upgrade() { model.learned() });
        }
        self.read_choices();
    }

    fn read_choices(&self) {
        let output = device().sound_output();
        self.sound_output.set(output);
        let (look, picture) = (SubtitleSettings::look(self.is_anime()), self.wishes.now().kept.picture.unwrap_or_default());
        self.choices.update(|choices| {
            choices.sound = SoundSettings::look(output);
            choices.keeps_voices = SoundSettings::keeps_voices();
            choices.subtitle_look = look;
            choices.picture = picture;
        });
    }

    /// While this one waited, the viewer moved the subtitles of the film before it, or changed something in Settings. The player may have the film open with
    /// what counted then.
    fn read_again(&self) {
        let before = self.choices.peek();
        self.read_choices();
        let (Some(backend), now) = (self.backend(), self.choices.peek()) else { return };
        if now.subtitle_look != before.subtitle_look { backend.set_subtitle_look(&now.subtitle_look) }
        if now.sound != before.sound { backend.set_sound(&now.sound) }
        if now.keeps_voices != before.keeps_voices { backend.set_keeps_voices(now.keeps_voices) }
        if now.picture != before.picture { backend.set_picture(&now.picture) } else { backend.picture_settings_changed() }
    }

    fn go_on(&self) {
        self.is_preparing.set(false);
        self.read_again();
        self.stay_awake();
        timed(&self.opened, |watch| watch.start(uptime()));
        if self.has_failed() { return self.open() }
        self.with_backend(|backend| backend.set_waits(false));
        self.listen();
        self.give_way_later();
    }

    /// Closing it once more does nothing.
    pub fn close(&self) {
        self.note_late(None);
        if self.is_started() {
            self.note_battery();
            if let Some(words) = self.battery_use.borrow().summary() { PlayerLog::note(&words) }
        }
        let Some(system) = self.system() else {
            // It was only prepared.
            if self.backend.borrow().is_some() { self.take(None) }
            return;
        };
        self.save();
        self.keep_delay();
        self.back_online.cancel();
        system.stop();
        self.system.replace(None);
        self.take(None);
        self.small_window.set(SmallWindow::Ready);
        self.stop_torrent();
        device().stay_awake(false);
    }

    /// Whoever asks for that wants to see the film, whatever stopped or paused it before.
    pub fn retry(&self) {
        self.sets_playing(true);
        self.renew_or_open();
    }

    /// For this link only, and only until the player closes.
    pub fn play_from_unknown_server(&self) {
        self.choices.update(|choices| choices.trusts_server = true);
        self.open();
    }

    /// The source is shown with it from then on. The sound can start a moment after the picture.
    fn tell_what_is_in_it(&self) {
        if self.has_told.replace(true) { return }
        let me = self.me.clone();
        spawn(async move {
            exec::seconds(4.0).await;
            if let Some(model) = me.upgrade() { model.refresh_info() }
            exec::millis(200).await;
            let Some(model) = me.upgrade().filter(|model| model.is_started()) else { return };
            // Services play a short notice in place of a film that they don't have yet.
            if model.duration.peek() <= 180.0 { return }
            let sounds: Vec<_> = model.audio.peek_with(|audio| audio.iter().map(|track| track.sound.clone()).collect());
            let file = model.info.peek_with(|info| OpenedFile::found(info.as_ref().map_or(&[], |info| &info.rows), &sounds));
            if let Some(file) = file { model.report(PlayerReport::Learned(file)) }
        });
    }

    pub fn refresh_info(&self) {
        self.with_backend(|backend| backend.request_info());
        if let Some(me) = self.me.upgrade().filter(|_| self.is_torrent()) { spawn(async move { me.refresh_activity().await }); }
    }

    pub async fn refresh_activity(&self) {
        let Some(magnet) = self.item.peek_with(|item| item.magnet.clone()) else { return };
        let activity = self.torrents.activity(&magnet).await;
        self.activity.set(activity);
    }

    /// From now on this player has the film.
    fn take(&self, next: Option<Rc<dyn PlayerBackend>>) {
        self.silence.cancel();
        self.renewing.cancel();
        self.comes_back_on_return.set(false);
        self.relinking.cancel();
        self.stop_reaching();
        self.has_shown.set(false);
        self.comebacks.set(0);
        let age = self.backend_age.get() + 1;
        self.backend_age.set(age);
        if let Some(before) = self.backend.replace(None) {
            before.set_delegate(None);
            before.close();
        }
        if let Some(next) = &next {
            let me = self.me.clone();
            next.set_delegate(Some(Rc::new(move |event| if let Some(model) = me.upgrade().filter(|model| model.backend_age.get() == age) { model.hears(event) })));
            next.set_wishes(&self.wishes);
        }
        self.picture.set(next.as_ref().map(|next| next.view()));
        self.backend.replace(next);
        self.on_television.set(false);
        self.is_landing.set(false);
        self.television_ways.set(TelevisionWays::default());
        self.show_waiting(false);
        self.info.set(None);
        self.picture_state.set(PictureState::Plain);
        self.split.set(None);
    }

    /// Opens the film where it is now, with everything the viewer chose.
    fn open(&self) {
        let paused = !self.plays();
        self.paused.set(paused);
        self.renewing.cancel();
        self.renews_on_return.set(false);
        self.comes_back_on_return.set(false);
        self.stop_reaching();
        self.set_phase(Phase::Opening);
        self.report(PlayerReport::Paused(paused));
        self.showing.set(false);
        self.is_landing.set(false);
        self.server_is_unknown.set(false);
        timed(&self.opened, |watch| watch.start(uptime()));
        self.skipped.set(Stopwatch::default());
        self.silence.cancel();
        self.giving.cancel();
        self.asked_again.set(false);
        if self.lent_over.take().is_some() { self.lends_again.set(true) }
        self.missing.borrow_mut().clear();
        self.moves_later.set(false);
        if let Some(magnet) = self.item.peek_with(|item| item.magnet.clone()) { return self.find(magnet) }
        self.film.replace(self.item.peek());
        self.begin();
    }

    fn begin(&self) {
        let is_preparing = self.is_preparing.get();
        self.with_backend(|backend| backend.set_waits(is_preparing));
        self.launch();
        self.listen();
        self.give_way_later();
    }

    fn launch(&self) {
        let time = self.time.peek();
        self.launched_at.set(time);
        let (film, choices) = (self.film.borrow().clone(), self.choices.peek());
        self.with_backend(|backend| backend.open(&film, time, &choices));
    }

    // Casting

    /// The name of what the sound goes to, or `None` when it stays here.
    pub fn set_air_play(&self, name: Option<&str>) {
        let is_another = self.air_play_name.peek_with(|before| before.as_deref() != name);
        self.air_play_name.set(name.map(str::to_owned));
        if self.choices.peek_with(|choices| choices.air_plays) == name.is_some() {
            // This one may take what the one before couldn't, or need less.
            if name.is_none() || !is_another { return }
            self.moves_later.set(false);
            self.with_backend(|backend| backend.changed_television());
            return self.go_to_television();
        }
        self.choices.update(|choices| choices.air_plays = name.is_some());
        self.moves_later.set(false);
        self.with_backend(|backend| backend.set_air_plays(name.is_some()));
        if name.is_some() { self.go_to_television() }
    }

    fn go_to_television(&self) {
        // To open it again would close the small window, and out of sight nothing could start.
        let may_move = (self.is_opening() || self.is_ready_now()) && !self.is_finding.get() && !self.asleep.get() && !(self.away.get() && self.in_small_window());
        let Some(backend) = self.backend().filter(|_| may_move) else { return self.moves_later.set(true) };
        if backend.reaches_television() { return }
        if backend.reopens_for_television() { self.open() } else { self.tell_of_television(TelevisionProblem::OnlySound) }
    }

    fn may_be_on_television(&self) -> bool { self.choices.peek_with(|choices| choices.air_plays) }

    fn moved_to_television(&self, there: bool) {
        self.on_television.set(there);
        if !there { self.television_ways.set(TelevisionWays::default()) }
        self.stay_awake();
        // Its button for the next episode follows.
        self.tell_system();
    }

    /// Why the film is on this screen again.
    fn tell_of_television(&self, problem: TelevisionProblem) {
        self.told_later.set(self.away.get().then_some(problem));
        if !self.away.get() { self.television_problem.set(Some(problem)) }
    }

    /// The viewer sees or hears nothing on the television, or wants everything there again.
    pub fn try_television(&self, simpler: bool) { self.with_backend(|backend| backend.try_television(simpler)) }

    // Notices

    fn say(&self, text: String) { self.say_with(text, String::new(), None) }

    fn say_with(&self, text: String, button: String, undo: Option<Rc<dyn Fn()>>) {
        self.undo_notice.replace(undo);
        self.notice_button.set(button);
        self.notice.set(Some(text));
        self.said_at.set(clock::now());
        self.tells_of_missing.set(false);
        self.notice_end.cancel();
        if !self.is_covered.get() { self.end_notice_soon() }
    }

    fn end_notice_soon(&self) {
        let (me, time) = (self.me.clone(), if self.undo_notice.borrow().is_some() { 10.0 } else { 6.0 });
        self.notice_end.start(async move {
            exec::seconds(time).await;
            if let Some(model) = me.upgrade() { model.end_notice() }
        });
    }

    /// Takes back what the notice tells of, or does what it offers.
    pub fn undo(&self) {
        let undo = self.undo_notice.borrow().clone();
        self.end_notice();
        if let Some(undo) = undo { undo() }
    }

    fn end_notice(&self) {
        self.notice_end.cancel();
        self.notice.set(None);
        self.notice_button.set(String::new());
        self.undo_notice.replace(None);
        self.tells_of_missing.set(false);
    }

    // Torrents

    fn find(&self, magnet: Magnet) {
        self.asleep.set(false);
        self.activity.set(None);
        self.buffering.set(false);
        self.is_finding.set(true);
        let (me, torrents, id, stopping) = (self.me.clone(), self.torrents.clone(), self.id, self.stopping.take());
        self.finding.start(async move {
            // The engine could otherwise hear about the stop last, and end this search too.
            if let Some(mut stopping) = stopping { stopping.next().await; }
            let found = torrents.open(&magnet, id).await;
            if let Some(model) = me.upgrade() { model.found(found) }
        });
    }

    fn found(&self, torrent: Result<FoundTorrent, String>) {
        let torrent = match torrent {
            Ok(torrent) => torrent,
            Err(reason) => {
                self.is_finding.set(false);
                self.set_phase(Phase::Failed(reason));
                return self.tell_system();
            }
        };
        let link = torrent.chosen.as_ref().map(|video| torrent.link(video));
        self.videos.set(torrent.videos);
        self.item.update(|item| {
            if let Some(magnet) = &mut item.magnet { magnet.file = torrent.chosen.as_ref().map(|video| video.index) }
            if let Some(video) = torrent.chosen.as_ref().filter(|_| !item.keeps_title) { item.title = video.title() }
        });
        let (Some(video), Some(link)) = (torrent.chosen, link) else { return self.set_chooses_video(true) };
        if let Some(hear) = self.on_video.get() { hear(video) }
        self.film.replace(PlayerItem { url: link, ..self.item.peek() });
        self.is_finding.set(false);
        self.begin();
    }

    pub fn choose(&self, video: &TorrentFile) {
        self.set_chooses_video(false);
        if self.item.peek_with(|item| item.magnet.as_ref().and_then(|magnet| magnet.file)) == Some(video.index) { return }
        self.with_backend(|backend| backend.pause());
        // It belongs to the video before, and to the place in it.
        self.keep_delay();
        self.item.update(|item| {
            if let Some(magnet) = &mut item.magnet { magnet.file = Some(video.index) }
            item.keeps_title = false;
        });
        self.time.set(0.0);
        self.duration.set(0.0);
        self.buffered.set(0.0);
        self.last_saved.set(-1.0);
        self.cut_at.set(-1.0);
        self.audio.set(Vec::new());
        self.subtitles.set(Vec::new());
        self.wants_added.replace(None);
        self.chapters.set(Vec::new());
        self.fitter.shows(None);
        self.has_recalled_delay.set(false);
        self.recalled_delay.replace(None);
        self.said_slowly.set(false);
        self.choices.update(|choices| {
            let before = std::mem::take(choices);
            *choices = PlayerChoices {
                speed: before.speed, volume: before.volume, fills: before.fills, subtitle_look: before.subtitle_look, picture: before.picture, sound: before.sound,
                keeps_voices: before.keeps_voices, air_plays: before.air_plays, ..PlayerChoices::default()
            };
        });
        self.open();
    }

    /// The computer goes to sleep.
    pub fn left(&self) {
        self.away.set(true);
        // On a television it will be in sight, if it gets the time to start there.
        if self.is_opening() && self.plays() && self.may_be_on_television() { return }
        // Nothing starts to play out of sight. A torrent stops, and opens again on return.
        if self.is_opening() && !self.is_torrent() && !self.in_small_window() && self.plays() {
            self.hold();
            self.plays_on_return.set(true);
        }
        if self.is_opening() || self.is_idle() { self.sleep() }
    }

    pub fn returned(&self) {
        self.away.set(false);
        if let Some(problem) = self.told_later.get() { self.tell_of_television(problem) }
        self.listen();
        if self.comes_back_on_return.take() {
            // What failed out of sight doesn't count.
            self.comebacks.set(0);
            self.plays_as_before();
            return self.come_back();
        }
        if self.renews_on_return.get() && let Phase::Failed(reason) = self.phase.peek() {
            self.renews_on_return.set(false);
            self.plays_as_before();
            return if reason == PlaybackFailure::offline() && !self.is_offline.peek() { self.renew_or_open() } else { self.renew_or_fail(reason, false) };
        }
        if self.plays_on_return.get() { return self.resume() }
        if self.asleep.get() { return self.wake() }
        if self.moves_later.get() && self.is_ready_now() { return self.go_to_television() }
        if !self.is_torrent() { return }
        let (me, torrents) = (self.me.clone(), self.torrents.clone());
        spawn(async move {
            if torrents.answers().await { return }
            let Some(model) = me.upgrade() else { return };
            if !model.away.get() && !model.is_finding.get() && model.backend.borrow().is_some() { model.wake() }
        });
    }

    /// It only stopped because nobody was there, and opens again now.
    fn plays_as_before(&self) { if self.plays_on_return.take() { self.sets_playing(true) } }

    fn is_idle(&self) -> bool { if self.is_opening() || self.is_ready_now() { !self.plays() } else { true } }

    /// A computer that sleeps loses its connections, so a torrent that isn't playing stops before that.
    fn sleep(&self) {
        if !self.is_torrent() || self.asleep.get() || self.in_small_window() { return }
        self.asleep.set(true);
        self.stop_torrent();
    }

    /// Opens the film again where it was. One that ended or failed waits for the viewer.
    fn wake(&self) {
        self.asleep.set(true);
        if self.is_opening() || self.is_ready_now() { self.open() }
    }

    fn stop_torrent(&self) {
        if !self.is_torrent() { return }
        self.finding.cancel();
        self.is_finding.set(false);
        let (closing, (done, stopping)) = (self.torrents.close(self.id), exec::channel());
        self.stopping.replace(Some(stopping));
        spawn(async move {
            closing.await;
            done.send(());
        });
    }

    // What the viewer does

    pub fn toggle_play(&self) {
        if self.has_failed() {
            if !self.away.get() { self.retry() }        // nothing starts out of sight
            return;
        }
        if self.paused.peek() || self.is(&Phase::Ended) { self.play() } else { self.pause() }
    }

    pub fn play(&self) {
        if self.is(&Phase::Ended) {
            // Without a length it was a channel or the like, and only a new connection plays on.
            if self.duration.peek() <= 0.0 || self.moves_later.get() {
                self.time.set(0.0);
                return self.retry();
            }
            self.seek(0.0);
        }
        self.resume();
    }

    pub fn pause(&self) { self.hold() }

    /// The same without counting as the viewer's own choice.
    pub fn resume(&self) {
        self.sets_playing(true);
        self.paused.set(false);
        self.plays_on_return.set(false);
        if self.asleep.get() { self.open() } else if !self.is_finding.get() { self.with_backend(|backend| backend.play()) }
    }

    pub fn hold(&self) {
        self.sets_playing(false);
        self.paused.set(true);
        self.plays_on_return.set(false);
        self.with_backend(|backend| backend.pause());
    }

    /// One picture on, or back with -1. The film stays paused there.
    pub fn step(&self, way: i64) {
        let has_ended = self.is(&Phase::Ended);
        if !(self.is_ready_now() || has_ended && way < 0 && !self.moves_later.get()) || self.asleep.get() { return }
        if has_ended { self.set_phase(Phase::Ready) }
        if !self.paused.peek() { self.pause() }
        self.with_backend(|backend| backend.step(way));
    }

    /// Hands out a file in the format that the viewer chose, or nothing if this film has no picture to give.
    pub fn take_picture(&self, done: impl FnOnce(Option<PathBuf>) + 'static) {
        let Some(backend) = self.backend().filter(|_| self.is_ready_now() || self.is(&Phase::Ended)) else { return done(None) };
        let folder = places::temporary().join("Pictures of films");
        // The one before has gone wherever it was sent.
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::create_dir_all(&folder);
        let file = folder.join(self.item.peek_with(|item| PlayerModel::picture_name_of(&item.title, self.time.peek(), PictureFormat::chosen(device().picture_formats()))));
        backend.take_picture(&file.clone(), Box::new(move |is_there| done(is_there.then_some(file))));
    }

    /// "Dune, 1.02.03.25.png". With the hundredths, because two pictures beside each other shall not have the same name.
    pub fn picture_name_of(title: &str, time: f64, format: PictureFormat) -> String {
        let name: String = title.chars().map(|letter| if "/\\:?%*|\"<>".contains(letter) || letter.is_control() { ' ' } else { letter }).take(80).collect();
        let hundredths = (time.max(0.0) * 100.0).floor() as i64 % 100;
        format!("{}, {}.{hundredths:02}.{}", name.trim(), Clock::text(time).replace(':', "."), format.ending())
    }

    /// What came isn't the film.
    pub fn refuse(&self, why: String) {
        self.hold();
        self.set_phase(Phase::Failed(why));
        self.tell_system();
    }

    pub fn skip(&self, seconds: f64) {
        if let Some(hear) = self.on_skip.get() { hear(seconds) }
        self.move_to(self.time.peek() + seconds, true, true);
    }

    /// A long drag doesn't need the exact frame, and the nearest keyframe is there much sooner.
    /// - `is_picked`: the place was chosen by its picture.
    pub fn drag(&self, target: f64, is_picked: bool) {
        self.move_to(target, is_picked || Dragging::needs_exact_place(self.duration.peek(), target - self.time.peek()), false)
    }

    /// Also while a film that is known opens again, such as after a broken connection.
    pub fn takes_skips(&self) -> bool {
        let is_known = self.duration.get() > 0.0;
        self.phase.with(|phase| matches!(phase, Phase::Ready | Phase::Ended) || *phase == Phase::Opening && is_known)
    }

    pub fn seek(&self, target: f64) { self.move_to(target, true, false) }

    fn move_to(&self, target: f64, exact: bool, is_skip: bool) {
        let (duration, phase) = (self.duration.peek(), self.phase.peek());
        if !(matches!(phase, Phase::Ready | Phase::Ended) || phase == Phase::Opening && duration > 0.0) { return }
        let place = if duration > 0.0 { target.min(duration) } else { target }.max(0.0);
        if phase == Phase::Opening {
            // The player goes there once it can, if it isn't opened there to begin with.
            self.time.set(place);
            self.moved_since.set(true);
            return self.tell_place();
        }
        self.time.set(place);
        self.seeking_until.set(Some(clock::now() + Duration::from_secs(1)));
        self.lands_nearby.set(!exact);
        if self.asleep.get() || phase == Phase::Ended && self.moves_later.get() {
            self.open();
            return self.tell_place();
        }
        if phase == Phase::Ended { self.set_phase(Phase::Ready) }
        timed(&self.skipped, |watch| watch.start(uptime()));
        self.is_landing.set(true);
        self.with_backend(|backend| if is_skip { backend.skip(place) } else { backend.seek(place, exact) });
        self.tell_system();
        // Last, because whoever hears of it can move the film once more.
        self.tell_place();
    }

    /// Another source, or the next evening, goes on from where the viewer went, also if the film never gets there.
    fn tell_place(&self) {
        let (to, of) = (self.time.peek(), self.duration.peek());
        if of > 0.0 { self.report(PlayerReport::Moved { to, of }) }
    }

    pub fn set_speed(&self, value: f64) {
        self.choices.update(|choices| choices.speed = value);
        self.with_backend(|backend| backend.set_speed(value));
        self.tell_system();
    }

    pub fn set_keeps_voices(&self, on: bool) {
        self.choices.update(|choices| choices.keeps_voices = on);
        SoundSettings::set_keeps_voices(on);
        self.with_backend(|backend| backend.set_keeps_voices(on));
    }

    pub fn set_volume(&self, value: f64) {
        let value = value.clamp(0.0, 1.0);
        self.choices.update(|choices| choices.volume = value);
        self.with_backend(|backend| backend.set_volume(value));
    }

    /// For as long as this film is open.
    pub fn set_repeats(&self, on: bool) { self.repeats.set(on) }

    fn play_again(&self) {
        if !self.repeats.peek() { return }
        self.seek(0.0);
        self.resume();
    }

    /// For a film that lies on its side, or for someone who does.
    pub fn turn_picture(&self) { self.turn_picture_to(self.turns.peek() + 1) }
    pub fn turn_picture_to(&self, turns: i64) { self.turns.set(turns.rem_euclid(4)) }

    /// Quieter for a moment, whatever the volume is. 1 is as usual.
    pub fn fade(&self, part: f64) { self.with_backend(|backend| backend.fade(part)) }

    pub fn set_fills(&self, on: bool) {
        self.choices.update(|choices| choices.fills = on);
        self.with_backend(|backend| backend.set_fills(on));
    }

    pub fn toggle_small_window(&self) { self.small_window.set(if self.in_small_window() { SmallWindow::Ready } else { SmallWindow::Open }) }

    fn save(&self) {
        self.wishes.keep_now();
        let (time, duration) = (self.time.peek(), self.duration.peek());
        if duration <= 0.0 { return }
        self.last_saved.set(time);
        if let Some(hear) = self.on_progress.get() { hear(time, duration) }
    }

    /// The screen may turn off when there is nothing to watch on it, such as when a season waits for a choice.
    fn stay_awake(&self) {
        if self.is_preparing.get() { return }        // the film before it decides
        let watches = self.is_ready_now() || self.is_opening() && !self.chooses_video.peek();
        device().stay_awake(watches && !self.paused.peek() && !self.on_television.peek());
    }
}

impl LendsSubtitles for PlayerModel {
    fn lend_subtitles(&self) -> bool { PlayerModel::lend_subtitles(self) }
    fn take_subtitles_back(&self) { PlayerModel::take_subtitles_back(self) }
}
