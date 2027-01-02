//! Stands in for a player, so nothing is opened or heard.

use super::{FilmMaker, PlayerModel};
use crate::core::Url;
use crate::player::look::{PictureLoad, SoundLook, SubtitleLook};
use crate::player::tracks::{Heard, SubtitlePlaces, SubtitleTiming, TrackWishes};
use crate::player::{Delegate, Film, FilmView, NoTorrents, PictureLook, PlayerBackend, PlayerChoices, PlayerEvent, PlayerItem, PlayerSubtitle};
use pplay_base::{clock, exec};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// What was asked of it, in order.
pub struct Asked<T>(RefCell<Vec<T>>);
impl<T> Default for Asked<T> { fn default() -> Asked<T> { Asked(RefCell::default()) } }
impl<T: Clone> Asked<T> {
    fn add(&self, one: T) { self.0.borrow_mut().push(one) }
    pub fn all(&self) -> Vec<T> { self.0.borrow().clone() }
    pub fn last(&self) -> Option<T> { self.0.borrow().last().cloned() }
    pub fn len(&self) -> usize { self.0.borrow().len() }
    pub fn is_empty(&self) -> bool { self.0.borrow().is_empty() }
}

#[derive(Default)]
pub struct StandIn {
    delegate: RefCell<Option<Delegate>>,
    /// Like a player that isn't ready yet: it doesn't say that it plays or pauses.
    pub is_quiet: Cell<bool>,
    opened: Asked<(f64, PlayerChoices)>,
    pub link: RefCell<Option<Url>>,
    pub renewed: Asked<Url>,
    pub closed: Cell<bool>,
    pub waits: Cell<bool>,
    pub knows_tracks: Cell<bool>,
    pub has_answered: Cell<bool>,
    pub asks_again: Cell<bool>,
    pub seeks: Asked<f64>,
    pub steps: Asked<i64>,
    pub speeds: Asked<f64>,
    pub volumes: Asked<f64>,
    pub fades: Asked<f64>,
    pub chosen_subtitles: Asked<i64>,
    pub added_subtitles: Asked<String>,
    pub seconds: Asked<i64>,
    pub hidden: Asked<bool>,
    pub covers: Asked<i64>,
    pub looks: Asked<SubtitleLook>,
    pub pictures: Asked<PictureLook>,
    pub sounds: Asked<SoundLook>,
    pub settings_changes: Cell<u32>,
    pub film: Cell<Option<Film>>,
    pub picture_load: RefCell<Option<PictureLoad>>,
    pub delays: Asked<f64>,
    pub rates: Asked<f64>,
    pub places: Asked<SubtitlePlaces>,
    /// When the lines of the film's own subtitles begin.
    pub own_lines: RefCell<Vec<f64>>,
    pub knows_lines_ahead: Cell<bool>,
    /// What there is to hear in the film so far.
    pub heard: RefCell<Option<Arc<Heard>>>,
    pub stopped_listening: Cell<u32>,
    pub reaches_television: Cell<bool>,
    pub stays_from_television: Cell<bool>,
    pub air_plays: Asked<bool>,
    pub simpler: Asked<bool>,
    pub changes: Cell<u32>,
}

impl StandIn {
    pub fn new() -> Rc<StandIn> { Rc::new(StandIn { knows_lines_ahead: Cell::new(true), ..StandIn::default() }) }
    pub fn say(&self, event: PlayerEvent) {
        let hear = self.delegate.borrow().clone();
        if let Some(hear) = hear { hear(event) }
    }
    /// How often it opened a film.
    pub fn opened(&self) -> usize { self.opened.len() }
    /// Where it did, each time.
    pub fn places_opened(&self) -> Vec<f64> { self.opened.all().into_iter().map(|one| one.0).collect() }
    /// What it was given the last time.
    pub fn last(&self) -> (f64, PlayerChoices) { self.opened.last().expect("a film was opened") }
    pub fn link(&self) -> String { self.link.borrow().as_ref().map(Url::to_string).unwrap_or_default() }
}

/// A film that this player gets.
pub fn model_of(item: PlayerItem, player: &Rc<StandIn>, wishes: Rc<TrackWishes>, patience: Duration) -> Rc<PlayerModel> {
    let player = player.clone();
    PlayerModel::new(item, &FilmMaker { patience, ..FilmMaker::new(Rc::new(move || player.clone() as Rc<dyn PlayerBackend>), Rc::new(NoTorrents)) }, wishes)
}

/// Turns the clock on by so many seconds, and does all that is due meanwhile, each at its time.
pub fn pass(seconds: f64) {
    let end = clock::now() + Duration::from_secs_f64(seconds);
    loop {
        while exec::run_due() {}
        match exec::next_due() { Some(at) if at <= end => clock::turn(at.saturating_duration_since(clock::now()) + Duration::from_micros(1)), _ => break }
    }
    clock::turn(end.saturating_duration_since(clock::now()));
    while exec::run_due() {}
}
/// Until it is so, but not for longer than three seconds.
pub fn until(is_so: impl Fn() -> bool) { for _ in 0..300 { if is_so() { return } pass(0.01) } }

impl PlayerBackend for StandIn {
    fn set_delegate(&self, delegate: Option<Delegate>) { self.delegate.replace(delegate); }
    fn view(&self) -> FilmView { thread_local!(static VIEW: FilmView = FilmView::new(())); VIEW.with(Clone::clone) }
    fn set_waits(&self, waits: bool) { self.waits.set(waits) }
    fn knows_tracks(&self) -> bool { self.knows_tracks.get() }
    fn has_answered(&self) -> bool { self.has_answered.get() || self.knows_tracks.get() }
    fn open(&self, item: &PlayerItem, start: f64, choices: &PlayerChoices) {
        self.opened.add((start, choices.clone()));
        self.link.replace(Some(item.url.clone()));
    }
    fn close(&self) { self.closed.set(true) }
    fn asks_again(&self) -> bool { self.asks_again.get() }
    fn renew(&self, item: &PlayerItem) { self.renewed.add(item.url.clone()) }
    fn play(&self) { if !self.is_quiet.get() { self.say(PlayerEvent::Paused(false)) } }
    fn pause(&self) { if !self.is_quiet.get() { self.say(PlayerEvent::Paused(true)) } }
    fn seek(&self, place: f64, _: bool) { self.seeks.add(place) }
    fn step(&self, way: i64) { self.steps.add(way) }
    fn set_speed(&self, speed: f64) { self.speeds.add(speed) }
    fn set_volume(&self, volume: f64) { self.volumes.add(volume) }
    fn fade(&self, part: f64) { self.fades.add(part) }
    fn set_fills(&self, _: bool) {}
    fn select_audio(&self, _: i64) {}
    fn select_subtitles(&self, id: i64) { self.chosen_subtitles.add(id) }
    fn add_subtitles(&self, subtitles: &[PlayerSubtitle]) { for one in subtitles { self.added_subtitles.add(one.title.clone()) } }
    fn set_subtitle_timing(&self, timing: SubtitleTiming) {
        self.delays.add(timing.delay);
        self.rates.add(timing.rate);
    }
    fn set_subtitle_places(&self, places: SubtitlePlaces) { self.places.add(places) }
    fn can_learn_lines(&self, _: i64) -> bool { !self.own_lines.borrow().is_empty() }
    fn knows_lines_ahead(&self) -> bool { self.knows_lines_ahead.get() }
    fn learn_lines(&self, _: i64, tell: Box<dyn FnOnce(Vec<f64>)>) { tell(self.own_lines.borrow().clone()) }
    fn can_hear(&self) -> bool { self.heard.borrow().is_some() }
    fn learn_sound(&self, tell: Box<dyn FnOnce(Arc<Heard>)>) { tell(self.heard.borrow().clone().unwrap_or_default()) }
    fn stop_learning_sound(&self) { self.stopped_listening.set(self.stopped_listening.get() + 1) }
    fn set_subtitle_look(&self, look: &SubtitleLook) { self.looks.add(look.clone()) }
    fn set_covered(&self, part: i64) { self.covers.add(part) }
    fn select_second_subtitles(&self, id: i64) { self.seconds.add(id) }
    fn hide_subtitles(&self, hidden: bool) { self.hidden.add(hidden) }
    fn set_picture(&self, look: &PictureLook) { self.pictures.add(look.clone()) }
    fn picture_load(&self) -> Option<PictureLoad> { self.picture_load.borrow().clone() }
    fn picture_settings_changed(&self) { self.settings_changes.set(self.settings_changes.get() + 1) }
    fn set_sound(&self, look: &SoundLook) { self.sounds.add(look.clone()) }
    fn film(&self) -> Option<Film> { self.film.get() }
    fn reaches_television(&self) -> bool { self.reaches_television.get() }
    fn reopens_for_television(&self) -> bool { !self.stays_from_television.get() }
    fn set_air_plays(&self, on: bool) { self.air_plays.add(on) }
    fn changed_television(&self) { self.changes.set(self.changes.get() + 1) }
    fn try_television(&self, simpler: bool) { self.simpler.add(simpler) }
    fn request_info(&self) {}
}
