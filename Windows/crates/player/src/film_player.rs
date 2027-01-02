//! The engine as the app's player. Ported from `App/Player/AppleBackend.swift`, without what only Apple's player needed: converting films for it, guessing when its pictures are there,
//! and televisions. What the viewer chose goes in, [`PlayerEvent`]s come out, and a film whose server goes quiet is asked for again before anybody hears of it.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use pplay_base::exec::{self, Receiver};
use pplay_base::{TaskSlot, blocking, channel, clock, spawn, tr};
use pplay_decode::{PictureWish, Way};
use pplay_draw::geom::Size;
use pplay_engine::{Event, Jump, Opening, Player, Shows};
use pplay_film::{About, Link, Source, policy};
use pplay_logic::player::controls::SubtitleArea;
use pplay_logic::player::look::{PictureLoad, PictureLook, PictureSettings, SoundLook, SubtitleLook};
use pplay_logic::player::tracks::{Heard, SubtitlePlaces, SubtitleTiming, TrackLabel, TrackWish, TrackWishes};
use pplay_logic::player::{
    Chapter, Delegate, Film, FilmView, InHand, InfoRow, PlaybackFailure, PlaybackInfo, PlayerBackend, PlayerChoices, PlayerEvent, PlayerItem, PlayerLog, PlayerSubtitle, Smoothness, StepWatch,
    SubtitleKind,
};
use pplay_logic::title::DearData;
use pplay_reel::Fault;
use pplay_reel::ff::Kind;
use pplay_show::Show;
use pplay_show::screen::{Fit, place};
use pplay_words::{Choice, News as Said, Place, What};

use crate::easel::{Easel, Of, Paints};
use crate::effects::{Effects, Open};
use crate::seat::FilmSeat;
use crate::tracks::{self, FilmTrack};
use crate::words::{self, Stands, View};
use crate::{memory, picture_file};

/// Seconds of a clock that never jumps. Tests can turn it on.
fn now() -> f64 {
    thread_local! { static BEGAN: std::time::Instant = clock::now(); }
    BEGAN.with(|began| clock::now().saturating_duration_since(*began).as_secs_f64())
}
const LONG_AGO: f64 = f64::NEG_INFINITY;

/// What the window does with the engine's pictures.
pub type Hangs = Rc<dyn Fn(Event)>;

/// What counts from one opening to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    /// Where the film is, or where it opens.
    place: f64,
    /// The viewer went there while the film was opening.
    is_moved: bool,
    is_ready: bool, has_picture: bool, has_ended: bool, is_seeking: bool, is_waiting: bool,
    /// The engine says that something isn't there yet.
    is_dry: bool,
    /// When anything moved last, and when the film was last opened, moved or let play again, after which it loads for a while.
    last_move: f64, last_turn: f64,
    stood_since: Option<f64>,
    told: Option<(f64, f64, f64)>,
    told_shape: Option<f64>,
}
impl Default for Stand {
    fn default() -> Stand {
        Stand { place: 0.0, is_moved: false, is_ready: false, has_picture: false, has_ended: false, is_seeking: false, is_waiting: false, is_dry: false, last_move: 0.0, last_turn: 0.0,
            stood_since: None, told: None, told_shape: None }
    }
}
/// What counts for as long as the film is the same.
#[derive(Clone, Copy, Debug)]
struct Kept {
    /// There has been a picture, so it isn't the film's fault when it doesn't open again.
    has_shown: bool,
    /// The link was asked once more since then. Some hang, and answer at once the second time.
    asked_again: bool,
    /// When it last asked for a new link.
    wanted_link: f64,
    /// Where it last stood still although the film was there, and where it was opened once more because nothing else had helped, and how often.
    stood_still_at: f64, began_anew_at: f64, began_anew: u32,
    said_slowly: bool,
}
impl Default for Kept {
    fn default() -> Kept { Kept { has_shown: false, asked_again: false, wanted_link: LONG_AGO, stood_still_at: LONG_AGO, began_anew_at: LONG_AGO, began_anew: 0, said_slowly: false } }
}
/// What is chosen of the film. Numbers as in `PlayerTrack::id`, and 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Chosen { /// Its place among the sounds.
    sound: usize, subtitles: i64, second: i64, /// The number of the shown ones while their file is still on its way.
    loading: Option<i64>, hides: bool }

/// Plays films on that kind of screen. The window's thread only.
pub struct FilmPlayer<S: Paints> where Show<S>: Shows {
    me: Weak<FilmPlayer<S>>,
    engine: Option<Rc<Player<S>>>,
    easel: Option<Rc<dyn Easel>>,
    effects: Option<Rc<Effects>>,
    view: FilmView, seat: Cell<View>, below: Cell<f64>,
    delegate: RefCell<Option<Delegate>>,
    hangs: RefCell<Option<Hangs>>,
    wishes: RefCell<Option<Rc<TrackWishes>>>,
    item: RefCell<Option<PlayerItem>>, choices: RefCell<PlayerChoices>,
    /// The engine's number for what is open, and 0 for nothing.
    number: Cell<u32>,
    about: RefCell<Option<Arc<About>>>, film: Cell<Option<Film>>,
    sounds: RefCell<Vec<FilmTrack>>, texts: RefCell<Vec<FilmTrack>>, places: RefCell<SubtitlePlaces>,
    stand: Cell<Stand>, kept: Cell<Kept>, chosen: Cell<Chosen>, waits: Cell<bool>, fades: Cell<f64>,
    opening: RefCell<StepWatch>, smoothness: RefCell<Smoothness>, in_hand: RefCell<InHand>,
    clock: TaskSlot, watchdog: TaskSlot, ears: TaskSlot,
}

/// Hands on what the engine says, which comes on many threads.
type News = Receiver<(u32, Event)>;
pub type Tells = Box<dyn Fn(u32, Event) + Send + Sync>;

impl<S: Paints> FilmPlayer<S> where Show<S>: Shows {
    /// - `make`: the engine with its screen, its sound and its fonts. It is given whom it tells.
    pub fn new(make: impl FnOnce(Tells) -> std::io::Result<Player<S>>) -> Rc<FilmPlayer<S>> {
        let (sender, news) = channel();
        let engine = make(Box::new(move |number, event| sender.send((number, event)))).inspect_err(|problem| log::error!("there is no player: {problem}")).ok().map(Rc::new);
        let player = Rc::new_cyclic(|me: &Weak<FilmPlayer<S>>| {
            let easel = engine.as_ref().map(|engine| Rc::new(Of(engine.clone())) as Rc<dyn Easel>);
            let effects = easel.clone().map(|easel| { let me = me.clone(); Effects::new(easel, Rc::new(move |event| if let Some(me) = me.upgrade() { me.report(event) })) });
            FilmPlayer {
                me: me.clone(), easel, effects, engine, view: FilmView::new(FilmSeat::default()), seat: Cell::default(), below: Cell::new(0.0), delegate: RefCell::default(), hangs: RefCell::default(),
                wishes: RefCell::default(), item: RefCell::default(), choices: RefCell::default(), number: Cell::new(0), about: RefCell::default(), film: Cell::new(None),
                sounds: RefCell::default(), texts: RefCell::default(), places: RefCell::default(), stand: Cell::default(), kept: Cell::default(), chosen: Cell::default(), waits: Cell::new(false),
                fades: Cell::new(1.0), opening: RefCell::default(), smoothness: RefCell::default(), in_hand: RefCell::default(), clock: TaskSlot::new(), watchdog: TaskSlot::new(), ears: TaskSlot::new(),
            }
        });
        player.ears.start(FilmPlayer::hear_all(player.me.clone(), news));
        player
    }
    async fn hear_all(me: Weak<FilmPlayer<S>>, mut news: News) {
        while let Some((number, event)) = news.next().await {
            let Some(me) = me.upgrade() else { return };
            // Late answers to an earlier opening don't count.
            if number == me.number.get() { me.heard(event) }
        }
    }

    /// For whoever has the window: the film's plane and what belongs to it go there.
    pub fn set_hangs(&self, hangs: Option<Hangs>) { self.hangs.replace(hangs); }
    /// For the window that it is played in.
    #[allow(dead_code, reason = "only Windows has one")]
    pub(crate) fn seat(&self) -> &FilmSeat { FilmSeat::of(&self.view).expect("it was made with one") }
    pub fn engine(&self) -> Option<&Rc<Player<S>>> { self.engine.as_ref() }

    /// The view that the film has in the window.
    /// - `scale`: how many pixels there are to a point.
    /// - `below`: what something else takes at the lower edge.
    pub fn set_seat(&self, size: Size, scale: f64, below: f64) {
        if (self.seat.replace(View { size, scale }), self.below.replace(below)) == (View { size, scale }, below) { return }
        self.placed();
    }

    // Small helpers

    fn with<T>(&self, what: impl FnOnce(&Player<S>) -> T) -> Option<T> { self.engine.as_deref().map(what) }
    fn with_effects(&self, what: impl FnOnce(&Effects)) { if let Some(effects) = &self.effects { what(effects) } }
    fn report(&self, event: PlayerEvent) { let hear = self.delegate.borrow().clone(); if let Some(hear) = hear { hear(event) } }
    fn change(&self, what: impl FnOnce(&mut Stand)) { let mut stand = self.stand.get(); what(&mut stand); self.stand.set(stand) }
    fn keep(&self, what: impl FnOnce(&mut Kept)) { let mut kept = self.kept.get(); what(&mut kept); self.kept.set(kept) }
    fn choose(&self, what: impl FnOnce(&mut Chosen)) { let mut chosen = self.chosen.get(); what(&mut chosen); self.chosen.set(chosen) }
    fn is_ready(&self) -> bool { self.stand.get().is_ready }
    fn plays(&self) -> bool { self.choices.borrow().playing }
    fn link(&self) -> Option<Link> { self.with(|engine| engine.link()).flatten() }
    fn length(&self) -> f64 { self.with(|engine| engine.length()).unwrap_or(0.0) }
    fn loaded_end(&self) -> f64 { self.with(|engine| engine.loaded()).unwrap_or(0.0).max(self.stand.get().place) }
    fn is_torrent(&self) -> bool { self.item.borrow().as_ref().is_some_and(|item| item.magnet.is_some()) }
    fn is_file(&self) -> bool { self.item.borrow().as_ref().is_some_and(|item| item.url.scheme() == "file") }
    fn is_hdr(&self) -> bool { self.film.get().is_some_and(|film| film.is_hdr()) }
    fn wish(&self) -> TrackWish { self.wishes.borrow().as_ref().map(|wishes| wishes.now()).unwrap_or_default() }
    fn files(&self) -> Vec<PlayerSubtitle> {
        let item = self.item.borrow();
        item.iter().flat_map(|item| &item.subtitles).chain(&self.choices.borrow().added_subtitles).cloned().collect()
    }

    // Opening and closing

    fn begin(&self) {
        let Some(item) = self.item.borrow().clone() else { return };
        let Some(engine) = &self.engine else { return self.report(PlayerEvent::failed(PlaybackFailure::not_opened())) };
        self.opening.borrow_mut().start(now());
        self.change(|stand| (stand.last_turn, stand.last_move) = (now(), now()));
        let choices = self.choices.borrow().clone();
        let source = Source {
            url: match item.url.to_file_path() { Ok(path) if item.url.scheme() == "file" => path.to_string_lossy().into_owned(), _ => item.url.to_string() },
            headers: item.headers.iter().map(|(name, value)| (name.clone(), value.clone())).collect(), trusts: choices.trusts_server, name: item.title.clone(), near: self.stand.get().place,
        };
        let pictures = PictureWish { adds_layer: PictureSettings::adds_second_layer(), ..PictureWish::default() };
        let number = engine.open(Opening {
            plays: choices.playing, is_held: self.waits.get(), speed: choices.speed, keeps_voices: choices.keeps_voices, volume: choices.volume.clamp(0.0, 1.0), sound: drawn(&choices.sound),
            delay: choices.sound.delay, pictures, ..Opening::of(source)
        });
        self.number.set(number);
        self.fit();
        self.update_waiting();
        self.opening.borrow_mut().note("given", now());
        let me = self.me.clone();
        // Four times a second while it plays, and once while it stands still, as more of it comes then too.
        self.clock.start(async move {
            loop {
                let Some(wait) = me.upgrade().map(|me| if me.plays() && !me.stand.get().has_ended { 250 } else { 1000 }) else { return };
                exec::millis(wait).await;
                if let Some(me) = me.upgrade() { me.moved() }
            }
        });
    }

    /// The order matters: the log wants to know how it went before the film is gone.
    fn stop(&self) {
        self.note_standstill(false);
        self.smoothness.borrow_mut().went(now());
        if self.number.get() != 0 {
            let load = self.load();
            if let Some(words) = self.smoothness.borrow().summary(self.dropped(), load.as_ref()) { PlayerLog::note(&[Some(words), self.hangs()].into_iter().flatten().collect::<Vec<_>>().join(", ")) }
        }
        self.smoothness.replace(Smoothness::default());
        for slot in [&self.clock, &self.watchdog] { slot.cancel() }
        self.number.set(0);
        self.with(|engine| engine.close());
        self.with_effects(Effects::stop);
        let place = self.stand.get().place;
        self.stand.set(Stand { place, ..Stand::default() });
        (self.about.replace(None), self.film.set(None));
    }

    /// Opens the film once more where it is.
    fn begin_again(&self) { self.stop(); self.begin() }

    fn opened(&self, about: Arc<About>) {
        let number = self.number.get();
        self.film.set(Some(tracks::film(&about)));
        self.sounds.replace(FilmTrack::all(&about, Kind::Sound));
        self.texts.replace(FilmTrack::all(&about, Kind::Words));
        self.about.replace(Some(about.clone()));
        let choices = self.choices.borrow().clone();
        let sound = self.first_sound();
        self.chosen.set(Chosen { sound, hides: self.chosen.get().hides, ..Chosen::default() });
        self.hear();
        self.load_ahead();

        let (texts, files) = (self.texts.borrow().len(), self.files());
        let labels: Vec<TrackLabel> = self.texts.borrow().iter().map(|track| track.label.clone()).chain(files.iter().map(PlayerSubtitle::label)).collect();
        let heard = self.sounds.borrow().get(sound).map(|track| track.label.language.clone()).unwrap_or_default();
        let (wish, count) = (self.wish(), labels.len() as i64);
        let number_of = |place: Option<usize>| place.map_or(0, |place| place as i64 + 1);
        let mut subtitles = choices.subtitles.unwrap_or_else(|| number_of(wish.subtitles_among(&labels, &heard)));
        if !(0..=count).contains(&subtitles) { subtitles = 0 }
        let mut second = choices.second_subtitles.unwrap_or_else(|| number_of(wish.second_among(&labels, usize::try_from(subtitles - 1).ok())));
        if !(0..=count).contains(&second) || subtitles == 0 || second == subtitles { second = 0 }
        self.choose(|chosen| (chosen.subtitles, chosen.second) = (subtitles, second));
        log::debug!("{} sounds, {texts} subtitles and {} files: {sound}, {subtitles} and {second} are chosen", self.sounds.borrow().len(), files.len());
        self.place_subtitles();
        self.show_subtitles();

        self.change(|stand| (stand.is_ready, stand.last_move) = (true, now()));
        self.opening.borrow_mut().note("ready", now());
        if let Some(film) = self.film.get() {
            if let Some(wishes) = &*self.wishes.borrow() { self.with_effects(|effects| effects.set_wishes(wishes)) }
            self.with_effects(|effects| { effects.set_plays(choices.playing); effects.begin(Open { film, fps: about.fps, megabits: about.megabits }) });
        }
        // Whoever hears this may open another film at once.
        let chapters = Chapter::all(&about.chapters.iter().map(|one| (one.title.as_str(), one.at)).collect::<Vec<_>>(), about.length);
        let is_same = || self.number.get() == number;
        self.report(PlayerEvent::Ready);
        if is_same() { self.report_tracks() }
        if is_same() { self.tell_shape() }
        if is_same() { self.report(PlayerEvent::Paused(!self.plays())) }
        if is_same() { self.moved() }
        if is_same() { self.report(PlayerEvent::Chapters(chapters)) }
        if is_same() { self.change(|stand| stand.is_moved = false) }
    }

    // What the engine says

    fn heard(&self, event: Event) {
        match event {
            Event::Opened(about) => self.opened(about),
            Event::Failed(fault) => self.failed(fault),
            Event::Picture { .. } => self.landed(),
            Event::Stepped { at } => { self.change(|stand| (stand.place, stand.last_move) = (at, now())); self.tell_time() }
            Event::Waits(is_dry) => { self.change(|stand| stand.is_dry = is_dry); self.update_waiting() }
            Event::Ended => self.ended(),
            // The reader goes on trying, and `check_stall` decides when that is enough.
            Event::Trouble(fault) => log::info!("more of the film didn't come: {fault}"),
            Event::NoPicture(fault) => self.give_up(Trouble { fault: Some(fault), ..Trouble::default() }),
            Event::NoSound(fault) => { PlayerLog::note(&format!("There is no sound: {fault}")); self.report(PlayerEvent::Notice(PlaybackFailure::message("audio output"))) }
            Event::Decodes(why) => PlayerLog::note(&format!("Another decoder took over: {why}")),
            Event::Height { stream, has } => {
                let mut sounds = self.sounds.borrow_mut();
                let Some(track) = sounds.iter_mut().find(|track| track.stream == stream && track.has_height != has) else { return };
                track.has_height = has;
                drop(sounds);
                if self.is_ready() { self.report_tracks() }
            }
            Event::Sound(format) => PlayerLog::note(&format!("The sound goes out at {} Hz to {} places, {:?}", format.rate, format.places.len(), format.way)),
            Event::NoBits(bits) => log::info!("the receiver doesn't take {bits:?}"),
            Event::Words(news) => self.heard_words(news),
            #[allow(unreachable_patterns, reason = "elsewhere there are no more")]
            other => { let hangs = self.hangs.borrow().clone(); if let Some(hangs) = hangs { hangs(other) } }
        }
    }
    fn heard_words(&self, news: Said) {
        match news {
            Said::Ready(Place::First) => self.subtitles_came(),
            Said::Missed(place) => {
                let (chosen, is_second) = (self.chosen.get(), place == Place::Second);
                if !is_second { self.subtitles_came() }
                self.report(PlayerEvent::MissedSubtitles { id: if is_second { chosen.second } else { chosen.subtitles }, second: is_second });
            }
            _ => {}
        }
    }
    /// The first picture after opening, or after the film was moved.
    fn landed(&self) {
        // Somebody moved it once more since then.
        if !self.is_ready() || !self.with(|engine| engine.state().has_picture).unwrap_or(false) { return }
        self.change(|stand| stand.is_seeking = false);
        self.smoothness.borrow_mut().went(now());
        self.in_hand.borrow_mut().starts(now());
        let number = self.number.get();
        if self.stand.get().has_picture { self.update_waiting(); self.report(PlayerEvent::Picture) } else { self.show_picture() }
        if self.number.get() == number { self.moved() }
    }
    fn show_picture(&self) {
        self.change(|stand| stand.has_picture = true);
        self.keep(|kept| (kept.has_shown, kept.asked_again) = (true, false));
        self.opening.borrow_mut().note("shown", now());
        let film = self.film.get().map_or_else(String::new, log_words);
        PlayerLog::note(&format!("PPlay’s player shows it: {film} at {} s, {}{}", self.stand.get().place as i64, self.opening.borrow().words(), self.answered()));
        self.update_waiting();
        let number = self.number.get();
        self.report(PlayerEvent::Picture);
        // A film like this one is work for a processor, and the card does it on its way if it can.
        let is_heavy = self.about.borrow().as_ref().is_some_and(|about| about.film.is_large() || about.film.codec != policy::Codec::H264 && about.film.width >= 1900);
        if self.number.get() == number && is_heavy && !self.kept.get().said_slowly && self.with(|engine| matches!(engine.way(), Some(Way::Processor { .. }))).unwrap_or(false) {
            self.keep(|kept| kept.said_slowly = true);
            self.report(PlayerEvent::DecodesSlowly);
        }
    }
    fn ended(&self) {
        let stand = self.stand.get();
        if !stand.is_ready || stand.is_seeking || !self.with(|engine| engine.state().has_ended).unwrap_or(false) { return }
        // The stream broke off, and everything that came in before has played.
        let is_live = self.about.borrow().as_ref().is_some_and(|about| about.is_live);
        if is_live && self.link().is_some_and(|link| link.cut_off()) { return self.give_up(Trouble { is_cut: true, ..Trouble::default() }) }
        self.change(|stand| (stand.has_ended, stand.is_dry) = (true, false));
        self.choices.borrow_mut().playing = false;
        self.with_effects(|effects| effects.set_plays(false));
        let number = self.number.get();
        self.report(PlayerEvent::Paused(true));
        if self.number.get() != number { return }
        self.update_waiting();
        // Last, because it can open the film again.
        self.report(PlayerEvent::Ended);
    }
    fn failed(&self, fault: Fault) {
        if let Fault::UnknownServer(why) = &fault {
            PlayerLog::note(&format!("The server couldn’t prove who it is: {why}"));
            self.stop();
            return self.report(PlayerEvent::Failed { reason: PlaybackFailure::unknown_server(), unknown_server: true });
        }
        self.give_up(Trouble { fault: Some(fault), ..Trouble::default() });
    }

    // Playing and moving

    /// Four times a second while it plays, and after anything that moves it.
    fn moved(&self) {
        let stand = self.stand.get();
        if !stand.is_ready || stand.is_seeking || stand.has_ended { return }
        let Some(at) = self.with(|engine| engine.place()).filter(|at| at.is_finite()) else { return };
        if at != stand.place && stand.has_picture { self.change(|stand| stand.last_move = now()) }
        self.change(|stand| stand.place = at);
        if stand.has_picture && self.plays() { self.smoothness.borrow_mut().plays(at) }
        let left = self.loaded_end() - at;
        if self.in_hand.borrow().looks(now()) { self.in_hand.borrow_mut().has(left, now()) }
        let number = self.number.get();
        self.watch_server();
        if self.number.get() == number { self.tell_time() }
    }
    fn tell_time(&self) {
        let next = (self.stand.get().place, self.length(), self.loaded_end());
        if self.stand.get().told == Some(next) { return }
        self.change(|stand| stand.told = Some(next));
        self.report(PlayerEvent::Time { at: next.0, duration: next.1, buffered: next.2 });
    }
    fn go(&self, to: f64, how: Jump) {
        let to = if to.is_finite() { to.max(0.0) } else { return };
        if !self.is_ready() {
            // It is opening, and goes there then.
            if self.item.borrow().is_some() { self.change(|stand| (stand.place, stand.is_moved) = (to, true)); self.with(|engine| engine.jump(to, how)); }
            return;
        }
        // Right at the end there is no picture to land on, and no end to reach.
        let length = self.length();
        let to = if length > 1.0 && how != Jump::Picture { to.min(length - 0.5) } else { to };
        self.change(|stand| { (stand.has_ended, stand.is_seeking, stand.is_dry, stand.place) = (false, true, true, to); (stand.last_move, stand.last_turn) = (now(), now()) });
        self.with(|engine| engine.jump(to, how));
        self.update_waiting();
    }

    /// How much of the film to have at hand.
    fn load_ahead(&self) {
        let (Some(link), Some(megabits)) = (self.link(), self.about.borrow().as_ref().map(|about| about.megabits)) else { return };
        let seconds = policy::loads_ahead(self.choices.borrow().speed, megabits, DearData::shared().is_on());
        link.load_ahead(seconds, u64::from(policy::buffer(memory::spare()).ahead) << 20);
    }

    // Waiting and failing

    fn update_waiting(&self) {
        let (stand, plays) = (self.stand.get(), self.plays());
        let stands = stand.has_picture && !stand.is_seeking && plays && !stand.has_ended && stand.is_dry;
        self.smoothness.borrow_mut().waits(stands, now());
        self.note_standstill(stands);
        let waiting = !stand.has_picture || stand.is_seeking || stands;
        if waiting == stand.is_waiting { return }
        self.change(|stand| (stand.is_waiting, stand.last_move) = (waiting, now()));
        if waiting {
            let me = self.me.clone();
            self.watchdog.start(async move { loop { exec::seconds(3.0).await; let Some(me) = me.upgrade() else { return }; me.check_stall() } });
        } else { self.watchdog.cancel() }
        self.report(PlayerEvent::Waiting(waiting));
    }

    /// The film plays on for a while with what is there, so there is time to get a new link before it stands still.
    fn watch_server(&self) {
        let (stand, Some(link)) = (self.stand.get(), self.link()) else { return };
        if self.is_torrent() || self.is_file() || now() - self.kept.get().wanted_link <= 15.0 { return }
        let end = self.loaded_end();
        let runs_dry = stand.has_picture && self.plays() && !stand.is_seeking && now() - stand.last_turn > 30.0 && link.asking() && end - stand.place < 8.0 && self.length() - end > 5.0;
        // Cut off: the server refuses, as when a link has run out.
        if link.silent_for() <= Duration::from_secs(5) && !link.cut_off() && !runs_dry { return }
        self.keep(|kept| kept.wanted_link = now());
        self.report(PlayerEvent::WantsLink);
    }

    /// Nothing says that a wait is hopeless, so this looks now and then while it lasts.
    fn check_stall(&self) {
        // Nobody came to it yet, and it is there.
        if self.waits.get() && self.is_ready() { return self.change(|stand| stand.last_move = now()) }
        let number = self.number.get();
        self.watch_server();
        if self.number.get() != number { return }
        let (stand, kept, link) = (self.stand.get(), self.kept.get(), self.link());
        let has = |what: fn(&Link) -> bool| link.as_ref().is_some_and(what);
        let (cut_off, arriving, asking) = (has(Link::cut_off), has(Link::arriving) && !self.is_file(), has(Link::asking));
        // It played before, the link is well, and still it waits without asking for anything.
        let stands_still = stand.has_picture && link.is_some() && !asking && !cut_off && !arriving;
        let limit = if cut_off { 0.0 }
            // People come and go.
            else if self.is_torrent() { if stand.has_picture { f64::INFINITY } else { 120.0 } }
            else if arriving { 60.0 }
            // The engine goes on asking, also at a new link. To begin again would throw away what is on its way.
            else if self.asks_again() && kept.has_shown { 45.0 }
            else if stands_still { 8.0 }
            else if kept.has_shown && !stand.has_picture && !kept.asked_again { 6.0 }
            else { 15.0 };
        if now() - stand.last_move <= limit { return }
        // It played before and nothing comes in any more, so it isn't the film.
        let is_cut = stand.has_picture && self.loaded_end() - stand.place < 1.0 && !arriving;
        self.give_up(Trouble { is_cut, is_stuck: true, stands_still, ..Trouble::default() });
    }

    fn give_up(&self, trouble: Trouble) {
        let (stand, kept) = (self.stand.get(), self.kept.get());
        let (is_ready, has_picture, place) = (stand.is_ready, stand.has_picture, stand.place);
        let is_cut = trouble.is_cut || self.link().is_some_and(|link| link.cut_off());
        let states = [("stuck", trouble.is_stuck), ("cut", is_cut), ("ready", is_ready), ("seen", has_picture), ("seen before", kept.has_shown && !has_picture)];
        let mut words = vec![self.film.get().map_or_else(String::new, log_words), format!("at {} s", place as i64)];
        if !has_picture { words.push(self.opening.borrow().words()) }
        words.extend(states.iter().filter(|state| state.1).map(|state| state.0.to_owned()));
        words.extend(trouble.fault.as_ref().map(ToString::to_string));
        if !has_picture { words.extend(self.link().map(|link| link.explain())) }
        words.retain(|one| !one.is_empty());
        PlayerLog::note(&format!("PPlay’s player gave up: {}", words.join(", ")));

        // Many changes at once can leave it waiting for something that nobody asks for. It goes on when it begins again there.
        if trouble.stands_still && (place - kept.stood_still_at).abs() > 10.0 {
            self.keep(|kept| kept.stood_still_at = place);
            return self.begin_again();
        }
        // Nothing helped, or the decoder gave up in the middle. Before the viewer hears about it, the film begins once more at this place. If it is the film's fault, that happens again
        // right there, and then it is over.
        let may = if trouble.is_stuck { !self.is_torrent() } else { trouble.fault.is_some() };
        if may && has_picture && !is_cut && kept.began_anew < 6 && (place - kept.began_anew_at).abs() > 10.0 {
            self.keep(|kept| (kept.began_anew_at, kept.began_anew) = (place, kept.began_anew + 1));
            return self.begin_again();
        }
        // It has shown this film, so it needs another connection.
        if !is_cut && kept.has_shown && !has_picture {
            if !kept.asked_again { self.keep(|kept| kept.asked_again = true); return self.begin_again() }
            self.stop();
            return self.report(PlayerEvent::LostTouch);
        }
        let message = if has_picture { PlaybackFailure::cut_off() } else { reason(trouble.fault.as_ref()) };
        self.stop();
        self.report(PlayerEvent::failed(message));
    }

    /// Why it stood still, for PlayerLog.
    fn note_standstill(&self, stands: bool) {
        let stand = self.stand.get();
        if stands {
            if stand.stood_since.is_none() && now() - stand.last_turn > 5.0 {
                self.change(|stand| stand.stood_since = Some(now()));
                self.in_hand.borrow_mut().stops(self.loaded_end() - stand.place);
            }
            return;
        }
        if let Some(since) = stand.stood_since.filter(|since| now() - since > 2.0) {
            let rate = self.about.borrow().as_ref().map_or(0.0, |about| about.megabits);
            let words: String = [self.in_hand.borrow().words(), (rate > 0.0).then(|| format!("{} Mbit/s", rate.round())), self.link().map(|link| link.account())]
                .into_iter().flatten().map(|one| format!(", {one}")).collect();
            PlayerLog::note(&format!("Stood still for {:.1} s at {} s{words}", now() - since, stand.place as i64));
        }
        self.change(|stand| stand.stood_since = None);
    }
    fn hangs(&self) -> Option<String> { self.link().map(|link| link.hung()).filter(|hung| *hung > 0).map(|hung| format!("{hung} hung requests asked again")) }
    /// How long the server took, for PlayerLog.
    fn answered(&self) -> String {
        let Some(answer) = self.link().and_then(|link| link.answer()) else { return String::new() };
        format!(", first answer after {:.1} s{}", answer.as_secs_f64(), self.hangs().map_or_else(String::new, |hangs| format!(", {hangs}")))
    }

    // Sound

    fn first_sound(&self) -> usize {
        let sounds = self.sounds.borrow();
        if let Some(id) = self.choices.borrow().audio.and_then(|id| usize::try_from(id - 1).ok()).filter(|id| *id < sounds.len()) { return id }
        self.wish().sound_among(&sounds.iter().map(|track| track.label.clone()).collect::<Vec<_>>()).unwrap_or(0)
    }
    fn hear(&self) {
        let stream = self.sounds.borrow().get(self.chosen.get().sound).map(|track| track.stream);
        self.with(|engine| engine.hear(stream));
    }
    fn apply_volume(&self) { let volume = (self.choices.borrow().volume * self.fades.get()).clamp(0.0, 1.0); self.with(|engine| engine.set_volume(volume)); }

    // Subtitles

    fn subtitles_came(&self) {
        if self.chosen.get().loading.is_none() { return }
        self.choose(|chosen| chosen.loading = None);
        if self.is_ready() { self.report_tracks() }
    }
    fn report_tracks(&self) {
        let chosen = self.chosen.get();
        let audio = tracks::sounds(&self.sounds.borrow(), chosen.sound);
        let subtitles = tracks::subtitles(&self.texts.borrow(), &self.files(), chosen.subtitles, chosen.second, chosen.loading);
        self.report(PlayerEvent::Tracks { audio, subtitles });
    }
    fn is_films_own(&self, id: i64) -> bool { id > 0 && id as usize <= self.texts.borrow().len() }
    fn kind_of(&self, id: i64) -> SubtitleKind {
        let Ok(place) = usize::try_from(id - 1) else { return SubtitleKind::Plain };
        let texts = self.texts.borrow();
        match texts.get(place) { Some(track) => SubtitleKind::of(track.codec), None => self.files().get(place - texts.len()).map_or(SubtitleKind::Plain, tracks::file_kind) }
    }
    fn stands(&self) -> Stands {
        let (chosen, choices) = (self.chosen.get(), self.choices.borrow());
        Stands {
            area: SubtitleArea::new(self.shape(), self.seat.get().size, self.below.get(), choices.fills), kind: self.kind_of(chosen.subtitles), has_second: chosen.second > 0,
            covered: choices.covered, is_hdr: self.is_hdr(),
        }
    }
    /// Where they stand, and how they look there.
    fn place_subtitles(&self) {
        let view = self.seat.get();
        if !view.is_there() || self.about.borrow().is_none() { return }
        let style = words::style(&self.choices.borrow().subtitle_look, self.stands());
        let film = self.about.borrow().as_ref().map_or((0, 0), |about| (about.film.width, about.film.height));
        let screen = words::screen(view, self.picture_place(), film, self.is_hdr());
        self.with(|engine| { engine.words().set_screen(&screen); engine.words().set_style(&style) });
    }
    fn drawn(&self, id: i64) -> Option<Choice> {
        let chosen = self.chosen.get();
        if id <= 0 { return None }
        let (choices, is_own) = (self.choices.borrow(), self.is_films_own(id));
        let what = if is_own { What::Stream(self.texts.borrow().get(id as usize - 1)?.stream) } else {
            let url = self.files().get(id as usize - 1 - self.texts.borrow().len())?.url.clone();
            What::File(match url.to_file_path() { Ok(path) if url.scheme() == "file" => path.to_string_lossy().into_owned(), _ => url.to_string() })
        };
        let mut choice = Choice { is_hidden: chosen.hides, ..Choice::of(what) };
        // The film's own fit as they are, also beside a file that had to be moved.
        if is_own == self.is_films_own(chosen.subtitles) { (choice.delay, choice.rate) = (choices.subtitle_delay, if choices.subtitle_rate > 0.0 { choices.subtitle_rate } else { 1.0 }) }
        if id == chosen.subtitles && !is_own { choice.places = self.places.borrow().pairs().iter().map(|pair| (pair.film, pair.file)).collect() }
        if id == chosen.second { choice.height = words::second_height(&choices.subtitle_look, self.stands()) }
        Some(choice)
    }
    fn show_subtitles(&self) {
        let chosen = self.chosen.get();
        let (first, second) = (self.drawn(chosen.subtitles), if chosen.second > 0 { self.drawn(chosen.second) } else { None });
        self.with(|engine| { engine.words().show(Place::First, first); engine.words().show(Place::Second, second) });
    }

    // Picture

    /// How wide the picture is for its height, as it is shown.
    fn shape(&self) -> Option<f64> { self.choices.borrow().picture.shape.ratio().or_else(|| self.about.borrow().as_deref().and_then(tracks::shape)) }
    /// Where it is in the view, in pixels.
    fn picture_place(&self) -> pplay_draw::geom::Rect { place(self.shape().unwrap_or(16.0 / 9.0), self.seat.get().pixels(), self.choices.borrow().fills) }
    fn tell_shape(&self) {
        let Some(shape) = self.shape() else { return };
        if self.stand.get().told_shape == Some(shape) { return }
        self.change(|stand| stand.told_shape = Some(shape));
        self.report(PlayerEvent::Shape(shape));
    }
    fn fit(&self) {
        let choices = self.choices.borrow();
        let fit = Fit { shape: choices.picture.shape.ratio(), fills: choices.fills, ..Fit::default() };
        drop(choices);
        if let Some(easel) = &self.easel { easel.fit(fit) }
    }
    fn placed(&self) {
        let view = self.seat.get();
        if !view.is_there() { return }
        let picture = self.picture_place();
        self.place_subtitles();
        if self.chosen.get().second > 0 { self.show_subtitles() }
        self.with_effects(|effects| effects.placed(Size { w: picture.w / view.scale, h: picture.h / view.scale }, view.scale));
    }

    // For the statistics

    fn dropped(&self) -> i64 { self.with(|engine| engine.report().tally.drops as i64).unwrap_or(0) }
    fn load(&self) -> Option<PictureLoad> {
        let painted = self.effects.as_ref().filter(|effects| effects.words().is_some())?.painted();
        let (report, fps) = (self.with(|engine| engine.report())?, self.about.borrow().as_ref().map_or(0.0, |about| about.fps));
        Some(PictureLoad {
            milliseconds: if painted.millis > 0.0 { painted.millis } else { report.took * 1000.0 }, limit: 1000.0 / if fps > 0.0 { fps } else { 24.0 } / self.choices.borrow().speed.max(0.25),
            skipped: report.tally.drops as i64, late: report.tally.late as i64, covered: report.tally.covered as i64, uneven: report.tally.uneven as i64, clock: report.hertz,
            waiting: 2, rests: !self.plays(), ..PictureLoad::default()
        })
    }
    fn effect_rows(&self) -> Vec<InfoRow> {
        let Some(effects) = &self.effects else { return vec![] };
        let Some(words) = effects.words() else { return vec![InfoRow::new("Shaders".into(), effects.sizing_words())] };
        let mut rows = vec![InfoRow::new("Shaders".into(), words)];
        if let Some(load) = self.load() {
            rows.push(InfoRow::new(tr!("Shader time"), format!("{:.1} of {:.0} ms", load.milliseconds, load.limit)));
            if load.skipped + load.late > 0 { rows.push(InfoRow::new(tr!("Skipped by shaders"), format!("{}{}", load.skipped, if load.late > 0 { format!(", {}", tr!("%@ late", load.late)) } else { String::new() }))) }
        }
        rows
    }
}

/// Why it can't go on.
#[derive(Default)]
struct Trouble { fault: Option<Fault>, is_cut: bool, /// Nothing happened for too long.
    is_stuck: bool, stands_still: bool }

/// For the viewer, about a film that never showed.
fn reason(fault: Option<&Fault>) -> String {
    match fault {
        Some(Fault::Unreadable(why)) if why.contains("no pictures") => PlaybackFailure::message("no audio or video"),
        Some(Fault::Unreadable(_) | Fault::Unknown(_)) => PlaybackFailure::message("format"),
        Some(Fault::Silent) => PlaybackFailure::silent(),
        _ => PlaybackFailure::not_opened(),
    }
}
fn drawn(look: &SoundLook) -> pplay_sound::Look {
    let made = look.engine();
    pplay_sound::Look { voices: made.voices, night: made.night, level: made.level, bass: made.bass, stereo: made.stereo, spatial: made.spatial, boost: made.boost }
}
fn log_words(film: Film) -> String {
    PlayerLog::words_of_film(&format!("{:?}", film.codec).to_lowercase(), film.bits, (film.width, film.height), &tracks::range_words(&film), film.is_redrawn)
}

impl<S: Paints> Drop for FilmPlayer<S> where Show<S>: Shows { fn drop(&mut self) { self.stop() } }

impl<S: Paints> PlayerBackend for FilmPlayer<S> where Show<S>: Shows {
    fn set_delegate(&self, delegate: Option<Delegate>) { self.delegate.replace(delegate); }
    fn view(&self) -> FilmView { self.view.clone() }

    fn set_waits(&self, waits: bool) {
        if self.waits.replace(waits) == waits || waits { return }
        self.change(|stand| (stand.last_move, stand.last_turn) = (now(), now()));
        self.with(|engine| engine.release());
    }
    fn set_wishes(&self, wishes: &Rc<TrackWishes>) {
        self.wishes.replace(Some(wishes.clone()));
        self.with_effects(|effects| effects.set_wishes(wishes));
    }
    fn knows_tracks(&self) -> bool { self.about.borrow().is_some() }
    fn has_answered(&self) -> bool { self.knows_tracks() || self.link().is_some_and(|link| link.has_answered()) }

    fn open(&self, item: &PlayerItem, start: f64, choices: &PlayerChoices) {
        self.stop();
        let is_same = self.item.borrow().as_ref().is_some_and(|now| now.url == item.url);
        if !is_same { self.kept.set(Kept { has_shown: self.kept.get().has_shown, ..Kept::default() }) }
        self.keep(|kept| (kept.asked_again, kept.began_anew) = (false, 0));
        self.item.replace(Some(item.clone()));
        self.choices.replace(choices.clone());
        self.places.replace(SubtitlePlaces::default());
        self.fades.set(1.0);
        self.with_effects(|effects| effects.set(&choices.picture));
        self.change(|stand| (stand.place, stand.is_moved) = (start.max(0.0), false));
        self.begin();
    }
    fn close(&self) {
        self.stop();
        self.item.replace(None);
    }
    fn asks_again(&self) -> bool { !self.is_torrent() && self.link().is_some_and(|link| link.repeats() && (link.asking() || link.arriving()) && !link.cut_off()) }
    fn renew(&self, item: &PlayerItem) {
        {
            let mut mine = self.item.borrow_mut();
            let Some(mine) = &mut *mine else { return };
            (mine.url, mine.headers) = (item.url.clone(), item.headers.clone());
        }
        let source = Source {
            url: item.url.to_string(), headers: item.headers.iter().map(|(name, value)| (name.clone(), value.clone())).collect(), trusts: self.choices.borrow().trusts_server, name: item.title.clone(),
            near: self.stand.get().place,
        };
        self.with(|engine| engine.renew(&source));
    }

    fn play(&self) {
        self.choices.borrow_mut().playing = true;
        self.change(|stand| (stand.has_ended, stand.last_turn) = (false, now()));
        self.smoothness.borrow_mut().went(now());
        self.with_effects(|effects| effects.set_plays(true));
        self.with(|engine| engine.play());
        if !self.is_ready() { return }
        self.report(PlayerEvent::Paused(false));
        self.update_waiting();
    }
    fn pause(&self) {
        self.choices.borrow_mut().playing = false;
        self.with_effects(|effects| effects.set_plays(false));
        self.with(|engine| engine.pause());
        if !self.is_ready() { return }
        self.report(PlayerEvent::Paused(true));
        self.update_waiting();
    }
    fn seek(&self, place: f64, exact: bool) { self.go(place, if exact { Jump::Exact } else { Jump::Near }) }
    fn step(&self, way: i64) {
        if !self.is_ready() { return }
        self.with(|engine| engine.step(way as i32));
        // One back is a jump of its own.
        if self.with(|engine| !engine.state().has_picture).unwrap_or(false) { self.change(|stand| (stand.is_seeking, stand.last_move) = (true, now())) }
    }
    fn take_picture(&self, file: &Path, done: Box<dyn FnOnce(bool)>) {
        let Some(easel) = self.easel.as_ref().filter(|_| self.stand.get().has_picture) else { return done(false) };
        let (tell, mut answer) = channel();
        easel.take(Box::new(move |picture| tell.send(picture)));
        let file = file.to_owned();
        spawn(async move {
            let picture = exec::within(Duration::from_secs(5), answer.next()).await.flatten().flatten();
            let Some(picture) = picture else { return done(false) };
            done(blocking(move || picture_file::write(&picture, &file).inspect_err(|problem| log::warn!("a picture wasn't saved: {problem}")).is_ok()).await);
        });
    }
    fn set_speed(&self, speed: f64) {
        self.choices.borrow_mut().speed = speed;
        let keeps = self.choices.borrow().keeps_voices;
        self.with(|engine| engine.set_speed(speed, keeps));
        self.load_ahead();
    }
    fn set_keeps_voices(&self, on: bool) {
        self.choices.borrow_mut().keeps_voices = on;
        let speed = self.choices.borrow().speed;
        self.with(|engine| engine.set_speed(speed, on));
    }
    fn set_volume(&self, volume: f64) { self.choices.borrow_mut().volume = volume; self.apply_volume() }
    fn fade(&self, part: f64) { self.fades.set(part); self.apply_volume() }
    fn set_fills(&self, fills: bool) { self.choices.borrow_mut().fills = fills; self.fit(); self.placed() }

    fn select_audio(&self, id: i64) {
        self.choices.borrow_mut().audio = Some(id);
        let Some(place) = usize::try_from(id - 1).ok().filter(|place| self.is_ready() && *place < self.sounds.borrow().len()) else { return };
        self.choose(|chosen| chosen.sound = place);
        self.hear();
        self.report_tracks();
    }
    fn select_subtitles(&self, id: i64) {
        self.choices.borrow_mut().subtitles = Some(id);
        if !self.is_ready() { return }
        let before = self.chosen.get();
        if id != before.subtitles {
            self.places.replace(SubtitlePlaces::default());
            let place = usize::try_from(id - 1 - self.texts.borrow().len() as i64).ok();
            let loads = place.is_some_and(|place| self.files().get(place).is_some_and(|file| file.url.scheme() != "file"));
            self.choose(|chosen| chosen.loading = loads.then_some(id));
        }
        self.choose(|chosen| { chosen.subtitles = id; if id == 0 || id == chosen.second { chosen.second = 0 } });
        self.place_subtitles();
        self.show_subtitles();
        self.report_tracks();
    }
    fn select_second_subtitles(&self, id: i64) {
        self.choices.borrow_mut().second_subtitles = Some(id);
        if !self.is_ready() { return }
        self.choose(|chosen| chosen.second = if id == chosen.subtitles { 0 } else { id });
        self.place_subtitles();
        self.show_subtitles();
        self.report_tracks();
    }
    fn add_subtitles(&self, subtitles: &[PlayerSubtitle]) {
        self.choices.borrow_mut().added_subtitles.extend_from_slice(subtitles);
        if self.is_ready() { self.report_tracks() }
    }
    fn hide_subtitles(&self, hidden: bool) { self.choose(|chosen| chosen.hides = hidden); self.show_subtitles() }
    fn set_subtitle_timing(&self, timing: SubtitleTiming) {
        self.choices.borrow_mut().set_subtitle_timing(timing);
        self.places.replace(SubtitlePlaces::default());
        self.show_subtitles();
    }
    fn set_subtitle_places(&self, places: SubtitlePlaces) { if *self.places.borrow() != places { self.places.replace(places); self.show_subtitles() } }
    fn set_subtitle_look(&self, look: &SubtitleLook) {
        self.choices.borrow_mut().subtitle_look = look.clone();
        self.place_subtitles();
        self.show_subtitles();
    }
    fn set_covered(&self, part: i64) {
        self.choices.borrow_mut().covered = part;
        self.place_subtitles();
        if self.chosen.get().second > 0 { self.show_subtitles() }
    }

    /// It is read some time ahead of what plays.
    fn can_learn_lines(&self, id: i64) -> bool { self.is_ready() && self.is_films_own(id) && self.kind_of(id) != SubtitleKind::Pictures }
    fn knows_lines_ahead(&self) -> bool { true }
    fn learn_lines(&self, id: i64, tell: Box<dyn FnOnce(Vec<f64>)>) {
        let stream = if self.can_learn_lines(id) { self.texts.borrow().get(id as usize - 1).map(|track| track.stream) } else { None };
        let (Some(stream), Some(words)) = (stream, self.with(|engine| engine.words().clone())) else { return tell(vec![]) };
        spawn(async move { tell(blocking(move || words.starts(stream)).await) });
    }
    fn can_hear(&self) -> bool { self.is_ready() && !self.sounds.borrow().is_empty() && !self.about.borrow().as_ref().is_some_and(|about| about.is_live) }
    fn learn_sound(&self, tell: Box<dyn FnOnce(Arc<Heard>)>) {
        let memory = if self.can_hear() { self.with(|engine| engine.listen()).flatten() } else { None };
        let Some(memory) = memory else { return tell(Arc::default()) };
        spawn(async move { tell(blocking(move || Arc::new(Heard { levels: memory.levels(), voices: memory.voices() })).await) });
    }
    fn stop_learning_sound(&self) { self.with(|engine| engine.stop_listening()); }

    fn set_picture(&self, look: &PictureLook) {
        let changes_shape = { let mut choices = self.choices.borrow_mut(); let is = choices.picture.shape != look.shape; choices.picture = look.clone(); is };
        if changes_shape { self.fit(); self.placed(); if self.is_ready() { self.tell_shape() } }
        self.with_effects(|effects| effects.set(look));
    }
    fn show_original(&self, on: bool) { self.with_effects(|effects| effects.compare(on)) }
    fn picture_load(&self) -> Option<PictureLoad> { self.load() }
    fn held(&self) -> Option<String> {
        let (film, painted) = (self.link().map(|link| link.held() >> 20), self.effects.as_ref().map(|effects| effects.painted().memory >> 20).filter(|size| *size > 0));
        let found: Vec<String> = [film.map(|size| format!("{size} of the film")), painted.map(|size| format!("{size} for drawing"))].into_iter().flatten().collect();
        (!found.is_empty()).then(|| found.join(", "))
    }
    fn picture_settings_changed(&self) { self.with_effects(Effects::refresh) }
    fn set_sound(&self, look: &SoundLook) {
        if self.choices.borrow().sound == *look { return }
        self.choices.borrow_mut().sound = *look;
        self.with(|engine| { engine.set_sound(drawn(look)); engine.set_delay(look.delay) });
    }
    fn film(&self) -> Option<Film> {
        let mut film = self.film.get()?;
        film.atmos = self.sounds.borrow().get(self.chosen.get().sound).is_some_and(|track| track.sound().format().height.is_some());
        Some(film)
    }
    fn upscales_anime(&self) -> bool { self.effects.as_ref().is_some_and(|effects| effects.upscales_anime()) }

    fn request_info(&self) {
        let (Some(film), Some(about)) = (self.film.get().filter(|_| self.is_ready()), self.about.borrow().clone()) else { return };
        let is_shaped = self.choices.borrow().sound.changes_sound();
        let mut rows = vec![InfoRow::new(tr!("Player"), tr!("PPlay’s own"))];
        rows.extend(PlaybackInfo::picture(&tracks::codec_words(&about), film.width, film.height, about.fps, &tracks::range_words(&film)));
        rows.push(InfoRow::new(tr!("Decoding"), match self.with(|engine| engine.way()).flatten() { Some(Way::Card { .. }) => tr!("Hardware"), Some(_) => tr!("Software"), None => tr!("Not started") }));
        rows.extend(self.effect_rows());
        rows.extend([
            InfoRow::new(tr!("Sound"), tracks::sound_words(self.sounds.borrow().get(self.chosen.get().sound), is_shaped)),
            InfoRow::new(tr!("Dropped frames"), self.dropped().to_string()),
            InfoRow::new(tr!("Stops to load"), self.smoothness.borrow().stop_words()),
            InfoRow::new(tr!("Downloaded ahead"), PlaybackInfo::time((self.loaded_end() - self.stand.get().place).max(0.0))),
        ]);
        self.report(PlayerEvent::Info(rows));
    }
}
