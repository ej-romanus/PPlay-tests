//! What fingers, a trackpad and a keyboard do with the film, and what the screen says about it meanwhile.

use super::held_picture::{HeldPicture, NoPicture};
use super::{EndStop, FilmKey, Levels, Pinch, Swipe, Volume};
use crate::player::controls::PlayerWords;
use crate::player::sleep::{SleepChoice, SleepTimer};
use crate::player::{PlaybackSettings, PlayerButton};
use crate::player::tracks::{ToldTrack, TrackOrder};
use crate::player::{Chapter, PlayerTrack};
use pplay_base::{Signal, TaskSlot, dates, exec, tr};
use pplay_draw::geom::{Point, point};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// What fingers need of the player. The pages' `PlayerModel` has all of it under these names.
pub trait TouchedFilm {
    fn time(&self) -> f64;
    fn duration(&self) -> f64;
    /// It is open and can play.
    fn is_ready(&self) -> bool;
    /// It can be moved: it is ready, or at its end, or opens and its length is known.
    fn takes_skips(&self) -> bool;
    /// It is on its way to another place.
    fn is_landing(&self) -> bool;
    fn is_paused(&self) -> bool;
    fn toggle_play(&self);
    fn skip(&self, seconds: f64);
    fn drag(&self, to: f64);
    fn seek(&self, to: f64);
    /// So many pictures, which pauses it.
    fn step(&self, way: i64);
    fn speed(&self) -> f64;
    fn set_speed(&self, speed: f64);
    fn volume(&self) -> f64;
    fn set_volume(&self, volume: f64);
    fn fills(&self) -> bool;
    fn set_fills(&self, fills: bool);
    fn chapters(&self) -> Vec<Chapter>;
    fn audio(&self) -> Vec<PlayerTrack>;
    fn select_audio(&self, id: i64);
    fn subtitles(&self) -> Vec<PlayerTrack>;
    /// Those that the panel lists.
    fn listed_subtitles(&self) -> Vec<PlayerTrack>;
    /// Their order there, which doesn't change with the one that is chosen.
    fn order_of_subtitles(&self) -> Vec<i64>;
    /// The one that the viewer can read, if they never said which.
    fn readable_subtitles(&self) -> Option<PlayerTrack>;
    /// 0 for none.
    fn select_subtitles(&self, id: i64);
    fn subtitle_delay(&self) -> f64;
    fn set_subtitle_delay(&self, delay: f64);
    /// What is done to the picture, in a word or two, or `None` for nothing.
    fn picture_name(&self) -> Option<String>;
    fn show_original_briefly(&self);
    /// False where there is none.
    fn toggle_small_window(&self) -> bool;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// So many seconds in all, for as long as the taps keep coming. Below 0 for back.
    Skipped(i64),
    /// A finger moves through the film, and hasn't let go.
    Moving { from: f64, to: f64 },
    Brightness(f64),
    Volume(f64),
    /// Faster for as long as a finger holds, or for good.
    Fast { stays: bool },
    Paused(bool),
    Word(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Loop { From(f64), Between(f64, f64) }

type Call = RefCell<Rc<dyn Fn()>>;

pub struct Fingers {
    pub shown: Signal<Option<Shown>>,
    /// A finger moves through the film, so nothing else may. Apart from `shown`, which changes with every move of the finger.
    pub is_moving: Signal<bool>,
    /// Fingers have the picture itself, and nothing else is on the screen meanwhile.
    pub is_carried: Signal<bool>,
    /// How many points a finger is past the end of the brightness or volume. Below 0 at the lower one.
    pub past: Signal<f64>,
    /// Only the button that unlocks it takes touches.
    pub is_locked: Signal<bool>,
    pub shows_unlock: Signal<bool>,
    /// Where the film was before it was moved far.
    pub came_from: Signal<Option<f64>>,
    /// Set from outside only for another source of the same film.
    pub repeats: Signal<Option<Loop>>,
    /// Someone has the screen read to them.
    pub reads_aloud: Cell<bool>,

    model: Rc<dyn TouchedFilm>,
    levels: Option<Rc<dyn Levels>>,
    /// A light tap from the device.
    feel: Call,
    /// The film was swiped away.
    leave: Call,
    /// The speed of a holding finger stays, so it is the viewer's choice from now on.
    keeps: Call,
    picture: RefCell<Rc<dyn HeldPicture>>,

    hiding: TaskSlot,
    hiding_unlock: TaskSlot,
    forgetting: TaskSlot,
    /// While a finger holds, and whether it slid up.
    speed_before: Cell<Option<f64>>,
    keeps_speed: Cell<bool>,
    swipe: Cell<Option<Swipe>>,
    swipe_began: Cell<f64>,
    may_leave: Cell<bool>,
    /// How far down the picture is, and whether it was ever far enough to close.
    down: Cell<f64>,
    was_far: Cell<bool>,
    pinch: Cell<Option<Pinch>>,
    would_fill: Cell<bool>,
    /// Where the finger was when it became clear what it does, and what that was then.
    origin: Cell<Point>,
    start: Cell<f64>,
    stop: Cell<EndStop>,
    last_subtitles: Cell<Option<i64>>,
    /// The last speed that wasn't the usual one.
    last_speed: Cell<f64>,
}

impl Fingers {
    pub const FAST: f64 = 2.0;
    /// Those that the player offers.
    pub const SPEEDS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

    pub fn new(model: Rc<dyn TouchedFilm>, levels: Option<Rc<dyn Levels>>, is_locked: bool) -> Rc<Fingers> {
        let nothing = || RefCell::new(Rc::new(|| {}) as Rc<dyn Fn()>);
        Rc::new(Fingers {
            shown: Signal::new(None), is_moving: Signal::new(false), is_carried: Signal::new(false), past: Signal::new(0.0), is_locked: Signal::new(is_locked),
            shows_unlock: Signal::new(false), came_from: Signal::new(None), repeats: Signal::new(None), reads_aloud: Cell::new(false), model, levels,
            feel: nothing(), leave: nothing(), keeps: nothing(), picture: RefCell::new(Rc::new(NoPicture)),
            hiding: TaskSlot::new(), hiding_unlock: TaskSlot::new(), forgetting: TaskSlot::new(), speed_before: Cell::new(None), keeps_speed: Cell::new(false),
            swipe: Cell::new(None), swipe_began: Cell::new(0.5), may_leave: Cell::new(false), down: Cell::new(0.0), was_far: Cell::new(false), pinch: Cell::new(None),
            would_fill: Cell::new(false), origin: Cell::new(point(0.0, 0.0)), start: Cell::new(0.0), stop: Cell::new(EndStop::new(0.5)), last_subtitles: Cell::new(None),
            last_speed: Cell::new(1.5),
        })
    }

    pub fn on_feel(&self, act: impl Fn() + 'static) { self.feel.replace(Rc::new(act)); }
    pub fn on_leave(&self, act: impl Fn() + 'static) { self.leave.replace(Rc::new(act)); }
    pub fn on_keep(&self, act: impl Fn() + 'static) { self.keeps.replace(Rc::new(act)); }
    /// The picture that fingers take along, once there is one.
    pub fn use_picture(&self, picture: Rc<dyn HeldPicture>) { self.picture.replace(picture); }
    fn feels(&self) { call(&self.feel) }
    fn held(&self) -> Rc<dyn HeldPicture> { self.picture.borrow().clone() }

    /// Where the finger that moves through the film would take it.
    pub fn moves_to(&self) -> Option<f64> { self.shown.with(|shown| if let Some(Shown::Moving { to, .. }) = shown { Some(*to) } else { None }) }

    fn show(&self, next: Shown, time: Option<f64>) {
        self.hiding.cancel();
        self.shown.set(Some(next));
        let (Some(time), shown) = (time, self.shown.state()) else { return };
        self.hiding.start(async move {
            exec::seconds(time).await;
            shown.set(None);
        });
    }

    /// For as long as it takes to read.
    pub fn say(&self, word: String) {
        let time = Fingers::reading(&word);
        self.say_for(word, time);
    }

    pub fn say_for(&self, word: String, time: Duration) { self.show(Shown::Word(word), Some(time.as_secs_f64())) }

    pub fn reading(word: &str) -> Duration { Duration::from_secs_f64((0.8 + 0.055 * word.chars().count() as f64).clamp(1.6, 5.0)) }

    // Taps

    /// False when it did nothing, and is for the controls.
    /// - `part`: from 0 at the left edge to 1 at the right.
    pub fn tapped(&self, part: f64) -> bool {
        if self.is_locked.peek() {
            self.offer_unlock();
            return true;
        }
        let Some(side) = Swipe::side(part).filter(|side| self.sum(*side).is_some()) else { return false };
        self.skip(side, true);
        true
    }

    pub fn tapped_twice(&self, part: f64) {
        if self.is_locked.peek() { return self.offer_unlock() }
        match Swipe::side(part) { Some(side) => self.skip(side, true), None => self.toggle_play() }
    }

    /// Every further tap there counts for as long as the last skip shows.
    pub fn is_skipping(&self, part: f64) -> bool { Swipe::side(part).is_some_and(|side| self.sum(side).is_some()) }

    /// So many seconds in all that way, while a skip shows.
    pub fn skipped(&self, way: i64) -> Option<i64> { self.shown.with(|shown| skipped(shown, way)) }
    fn sum(&self, way: i64) -> Option<i64> { self.shown.peek_with(|shown| skipped(shown, way)) }

    /// - `way`: 1 for forward, -1 for back.
    /// - `feels`: not for a button, which one feels already.
    pub fn skip(&self, way: i64, feels: bool) {
        if self.is_locked.peek() || !self.model.takes_skips() { return }
        let step = PlaybackSettings::skip_step() * way;
        let sum = step + self.sum(way).unwrap_or(0);
        self.model.skip(step as f64);
        if feels { self.feels() }
        self.show(Shown::Skipped(sum), Some(0.9));
    }

    pub fn toggle_play(&self) {
        if self.is_locked.peek() { return }
        self.model.toggle_play();
        self.feels();
        self.show(Shown::Paused(self.model.is_paused()), Some(0.6));
    }

    // Holding for double speed

    pub fn holds(&self) {
        let speed = self.model.speed();
        if self.is_locked.peek() || !PlaybackSettings::holds_for_speed() || self.speed_before.get().is_some() || !self.model.is_ready() || self.model.is_paused()
            || speed >= Fingers::FAST { return }
        self.speed_before.set(Some(speed));
        self.keeps_speed.set(false);
        self.model.set_speed(Fingers::FAST);
        self.feels();
        self.show(Shown::Fast { stays: false }, None);
    }

    /// - `up`: how far the finger is above where it began to hold.
    pub fn holds_up(&self, up: f64) {
        if self.speed_before.get().is_none() || self.keeps_speed.get() || up < 40.0 { return }
        self.keeps_speed.set(true);
        call(&self.keeps);
        self.feels();
        self.show(Shown::Fast { stays: true }, None);
    }

    pub fn lets_go(&self) {
        let Some(before) = self.speed_before.take() else { return };
        if self.keeps_speed.get() { return self.show(Shown::Fast { stays: true }, Some(1.2)) }
        self.model.set_speed(before);
        if self.shown.peek_with(|shown| *shown == Some(Shown::Fast { stays: false })) { self.shown.set(None) }
    }

    /// The speed that the viewer chose, and not the one that only lasts for as long as a finger holds.
    pub fn chosen_speed(&self) -> f64 { self.speed_before.get().filter(|_| !self.keeps_speed.get()).unwrap_or_else(|| self.model.speed()) }

    // Swipes

    /// - `may_leave`: the picture is there to be swiped away, and nothing lies over it.
    pub fn swipe_begins(&self, part: f64, may_leave: bool) {
        self.swipe.set(None);
        self.swipe_began.set(part);
        self.may_leave.set(may_leave);
    }

    /// - `x`, `y`: how far the finger has come, to the right and down.
    /// - `width`: of the film's area.
    pub fn swipes(&self, x: f64, y: f64, width: f64) {
        if self.is_locked.peek() || self.speed_before.get().is_some() { return }
        if self.swipe.get().is_none() {
            let Some(next) = Swipe::begins(x, y, self.swipe_began.get(), PlaybackSettings::swipes_for_levels(), self.may_leave.get()) else { return };
            if !self.begin(next) { return }
            self.origin.set(point(x, y));
        }
        let (x, y, start) = (x - self.origin.get().x, y - self.origin.get().y, self.start.get());
        match self.swipe.get() {
            Some(Swipe::Across) => {
                let to = if Swipe::stays(x) { start } else { Swipe::place(start, x, width, self.model.duration()) };
                self.show(Shown::Moving { from: start, to }, None);
            }
            Some(Swipe::Brightness) => {
                let level = Swipe::level(start, y);
                if let Some(levels) = &self.levels { levels.set_brightness(level) }
                self.show(Shown::Brightness(level), None);
                self.meets(level, y);
            }
            Some(Swipe::Volume) => {
                let level = Swipe::level(start, y);
                self.set_volume(level);
                self.meets(level, y);
            }
            Some(Swipe::Away) => {
                self.down.set(self.held().follows(x, y));
                if self.down.get() < Swipe::FAR || self.was_far.replace(true) { return }
                self.feels();
            }
            None => {}
        }
    }

    fn begin(&self, next: Swipe) -> bool {
        match next {
            Swipe::Across => {
                if self.model.duration() <= 0.0 || !self.model.takes_skips() { return false }
                self.start.set(self.model.time());
                self.is_moving.set(true);
                self.feels();
            }
            Swipe::Brightness => {
                let Some(brightness) = self.levels.as_ref().and_then(|levels| levels.brightness()) else { return false };
                self.start.set(brightness);
                self.stop.set(EndStop::new(brightness));
            }
            Swipe::Volume => {
                if let Some(levels) = &self.levels { levels.open() }
                self.start.set(self.volume());
                self.stop.set(EndStop::new(self.start.get()));
            }
            Swipe::Away => {
                self.down.set(0.0);
                self.was_far.set(false);
                self.held().begins();
                self.is_carried.set(true);
            }
        }
        self.swipe.set(Some(next));
        true
    }

    /// The end of a level gives way a little, and one feels it.
    fn meets(&self, level: f64, y: f64) {
        self.past.set(Swipe::past(self.start.get(), y));
        let mut stop = self.stop.get();
        let feels = stop.reaches(level);
        self.stop.set(stop);
        if feels { self.feels() }
    }

    /// - `is_meant`: false when the system took the finger.
    /// - `speed`: down, as it let go.
    pub fn swipe_ends(self: &Rc<Self>, is_meant: bool, speed: f64) {
        let Some(swipe) = self.swipe.take() else { return };
        match swipe {
            Swipe::Across => {
                self.is_moving.set(false);
                let Some(Shown::Moving { from, to }) = self.shown.peek() else { return };
                self.shown.set(None);
                if !is_meant || from == to { return }
                let now = self.model.time();
                self.model.drag(to);
                self.moved(now);
            }
            Swipe::Brightness | Swipe::Volume => {
                if let Some(levels) = self.levels.as_ref().filter(|_| swipe == Swipe::Volume) { levels.close() }
                // With a spring of 0.3 seconds that bounces by a fifth.
                self.past.set(0.0);
                if let Some(shown) = self.shown.peek() { self.show(shown, Some(0.5)) }
            }
            Swipe::Away => {
                let picture = self.held();
                if is_meant && Swipe::leaves(self.down.get(), speed) {
                    let (leave, this) = (self.leave.borrow().clone(), Rc::downgrade(self));
                    picture.goes(Box::new(move || leave()), Box::new(move || if let Some(this) = this.upgrade() { this.is_carried.set(false) }));
                } else {
                    picture.comes_back(speed);
                    self.is_carried.set(false);
                }
            }
        }
    }

    // Two fingers

    /// - `may_move`: the picture is there, and nothing lies over it. Otherwise it only changes once they let go.
    pub fn pinch_begins(&self, may_move: bool) {
        let fills = self.model.fills();
        self.pinch.set(if self.is_locked.peek() || !may_move { None } else { self.held().pinch_begins(fills) });
        if self.pinch.get().is_none() { return }
        self.would_fill.set(fills);
        self.is_carried.set(true);
    }

    pub fn pinches(&self, scale: f64) {
        let Some(pinch) = self.pinch.get() else { return };
        self.held().pinches(pinch.scale(scale));
        let fills = pinch.ends(scale, 0.0);
        if self.would_fill.replace(fills) != fills { self.feels() }
    }

    /// - `speed`: how much larger it would be after a second.
    pub fn pinch_ends(self: &Rc<Self>, scale: f64, speed: f64, is_meant: bool) {
        let is_clear = is_meant && !(0.88..=1.12).contains(&scale);
        let Some(pinch) = self.pinch.take() else {
            if is_clear { self.set_fills(scale > 1.0) }
            return;
        };
        let fills = if is_meant { pinch.ends(scale, speed) } else { pinch.fills };
        let this = Rc::downgrade(self);
        self.held().settles(pinch.end(fills), Box::new(move || {
            let Some(this) = this.upgrade() else { return };
            if is_clear || fills != pinch.fills { this.set_fills(fills) }
            this.is_carried.set(false);
        }));
    }

    // Sound

    /// The device's own, or else the film's.
    fn volume(&self) -> f64 { self.levels.as_ref().and_then(|levels| levels.volume()).unwrap_or_else(|| self.model.volume()) }

    fn set_volume(&self, volume: f64) {
        if let Some(levels) = self.levels.as_ref().filter(|levels| levels.volume().is_some()) {
            levels.set_volume(volume);
            if self.model.volume() == 0.0 { self.model.set_volume(1.0) }
        } else {
            self.model.set_volume(volume);
            Volume::SAVED.set(self.model.volume());
        }
        self.show(Shown::Volume(volume), None);
    }

    fn louder(&self, step: f64) {
        if let Some(levels) = &self.levels { levels.open() }
        self.set_volume((self.volume() + step).clamp(0.0, 1.0));
        if let Some(levels) = &self.levels { levels.close() }
        if let Some(shown) = self.shown.peek() { self.show(shown, Some(1.0)) }
    }

    // Back to where it was

    /// The film has just gone to another place. A long way off, it offers to go back.
    pub fn moved(&self, place: f64) {
        self.forgetting.cancel();
        if (self.model.time() - place).abs() < 30.0 { return self.came_from.set(None) }
        self.came_from.set(Some(place));
        let (model, came_from) = (self.model.clone(), self.came_from.state());
        self.forgetting.start(async move {
            // The way back is only offered once the film is there.
            for _ in 0..24 {
                if !model.is_landing() { break }
                exec::millis(250).await;
            }
            exec::seconds(5.0).await;
            came_from.set(None);
        });
    }

    pub fn go_back(&self) {
        let Some(place) = self.came_from.peek() else { return };
        self.forgetting.cancel();
        self.came_from.set(None);
        self.model.seek(place);
        self.feels();
    }

    // Lock

    pub fn lock(&self) {
        self.lets_go();
        self.is_locked.set(true);
        self.feels();
        self.offer_unlock();
    }

    pub fn unlock(&self) {
        if !self.is_locked.peek() { return }
        self.hiding_unlock.cancel();
        self.is_locked.set(false);
        self.shows_unlock.set(false);
        self.feels();
    }

    pub fn offer_unlock(&self) {
        self.shows_unlock.set(true);
        self.hiding_unlock.cancel();
        // Nobody could find it again without seeing the screen.
        if self.reads_aloud.get() { return }
        let shows = self.shows_unlock.state();
        self.hiding_unlock.start(async move {
            exec::seconds(3.0).await;
            shows.set(false);
        });
    }

    /// A finger is on the button.
    pub fn keeps_unlock(&self) { self.hiding_unlock.cancel() }

    /// It let go too early.
    pub fn lets_unlock_go(&self) { if self.is_locked.peek() { self.offer_unlock() } }

    // Keys

    /// Does nothing for a key that is about more than the film.
    pub fn press(&self, key: FilmKey) {
        let model = &self.model;
        match key {
            FilmKey::Play => self.toggle_play(),
            FilmKey::Back => self.skip(-1, true),
            FilmKey::Forward => self.skip(1, true),
            FilmKey::Louder => self.louder(1.0 / 16.0),
            FilmKey::Quieter => self.louder(-1.0 / 16.0),
            FilmKey::Mute => {
                model.set_volume(if model.volume() > 0.0 { 0.0 } else { 1.0 });
                self.say(if model.volume() > 0.0 { tr!("Sound on") } else { tr!("Sound off") });
            }
            FilmKey::Slower => self.change_speed(Fingers::SPEEDS.into_iter().rfind(|speed| *speed < model.speed() - 0.01)),
            FilmKey::Faster => self.change_speed(Fingers::SPEEDS.into_iter().find(|speed| *speed > model.speed() + 0.01)),
            FilmKey::Skip => self.next_subtitles(),
            FilmKey::LastChapter => self.change_chapter(-1),
            FilmKey::NextChapter => self.change_chapter(1),
            FilmKey::Subtitles => self.toggle_subtitles(),
            FilmKey::Sound => self.next_sound(),
            FilmKey::Earlier => self.move_subtitles(-0.1),
            FilmKey::Later => self.move_subtitles(0.1),
            FilmKey::Fill => self.set_fills(!model.fills()),
            FilmKey::Window => if !model.toggle_small_window() { self.say(tr!("Picture in Picture isn’t possible here")) },
            FilmKey::Frame => model.step(1),
            FilmKey::LastFrame => model.step(-1),
            FilmKey::Loop => self.mark_loop(),
            FilmKey::Next | FilmKey::Episodes | FilmKey::Statistics | FilmKey::Take | FilmKey::Close => {}
        }
    }

    /// What holding a button of the player does, so that nobody has to open its panel for that.
    pub fn hold(&self, button: PlayerButton, sleep: &Rc<SleepTimer>) {
        if self.is_locked.peek() { return }
        match button {
            PlayerButton::Speed => {
                let now = self.model.speed();
                if now != 1.0 { self.last_speed.set(now) }
                self.change_speed(Some(if now == 1.0 { self.last_speed.get() } else { 1.0 }));
            }
            PlayerButton::Tracks => self.toggle_subtitles(),
            PlayerButton::Picture => {
                if self.model.picture_name().is_none() { return self.say(tr!("The picture is as it was made")) }
                self.model.show_original_briefly();
                self.say(tr!("As it was made, for 3 seconds"));
            }
            PlayerButton::Chapters => self.change_chapter(1),
            PlayerButton::Moment => self.mark_loop(),
            PlayerButton::Sleep => {
                sleep.set(if sleep.choice.peek().is_some() { None } else { Some(SleepChoice::Minutes(30)) });
                self.say(if sleep.choice.peek().is_some() { tr!("Sleep in 30 minutes") } else { tr!("Sleep timer off") });
            }
            PlayerButton::Sources | PlayerButton::Lock | PlayerButton::Episodes | PlayerButton::Next | PlayerButton::Airplay | PlayerButton::Window
                | PlayerButton::Fill | PlayerButton::Turn => {}
        }
    }

    /// So many tenths into the film.
    pub fn jump(&self, tenth: i64) {
        if self.is_locked.peek() || !self.model.takes_skips() || self.model.duration() <= 0.0 { return }
        self.go(self.model.duration() * tenth as f64 / 10.0);
    }

    fn go(&self, place: f64) {
        let before = self.model.time();
        self.model.seek(place);
        self.moved(before);
    }

    /// Back goes to this one's own start first, unless it has only just begun.
    fn change_chapter(&self, way: i64) {
        if !self.model.takes_skips() { return }
        let (all, now) = (self.model.chapters(), self.model.time());
        if all.len() <= 1 { return self.say(tr!("No chapters here")) }
        let place = if way > 0 { all.iter().position(|chapter| chapter.start > now + 0.5) }
            else { Some(all.iter().rposition(|chapter| chapter.start < now - 3.0).unwrap_or(0)) };
        let Some(place) = place else { return self.say(tr!("This is the last chapter")) };
        self.go(all[place].start);
        self.say(if all[place].title.is_empty() { tr!("Chapter %@", place + 1) } else { all[place].title.clone() });
    }

    pub fn set_fills(&self, fills: bool) {
        if self.is_locked.peek() { return }
        self.model.set_fills(fills);
        self.say(if fills { tr!("Fills the screen") } else { tr!("Shows the whole picture") });
    }

    fn change_speed(&self, speed: Option<f64>) {
        let Some(speed) = speed else { return };
        self.model.set_speed(speed);
        self.say(tr!("Speed %@", PlayerWords::speed(speed)));
    }

    fn select(&self, track: Option<&PlayerTrack>) {
        // As their list calls it, before the choice changes that.
        let name = track.map(|track| ToldTrack::all(&self.model.listed_subtitles()).get(&track.id).map_or_else(|| track.name.clone(), ToldTrack::words));
        self.model.select_subtitles(track.map_or(0, |track| track.id));
        self.say(name.map_or_else(|| tr!("Subtitles off"), |name| tr!("Subtitles: %@", name)));
    }

    fn toggle_subtitles(&self) {
        let tracks = self.model.subtitles();
        if tracks.is_empty() { return self.say(tr!("No subtitles here")) }
        if let Some(now) = tracks.iter().find(|track| track.selected) {
            self.last_subtitles.set(Some(now.id));
            return self.select(None);
        }
        let last = self.last_subtitles.get().and_then(|last| tracks.into_iter().find(|track| track.id == last)).or_else(|| self.model.readable_subtitles());
        if last.is_some() { self.select(last.as_ref()) } else { self.say(tr!("No subtitles in your language")) }
    }

    /// Through those that the panel lists, and then off. Add-ons can find hundreds, each of which would be fetched on the way.
    fn next_subtitles(&self) {
        let (listed, readable) = (self.model.listed_subtitles(), self.model.readable_subtitles());
        let mut tracks = TrackOrder::sorted(&listed.iter().collect::<Vec<_>>(), &self.model.order_of_subtitles());
        if tracks.is_empty() { tracks.extend(&readable) }
        if tracks.is_empty() {
            return self.say(if self.model.subtitles().is_empty() { tr!("No subtitles here") } else { tr!("No subtitles in your language") });
        }
        let next = tracks.iter().position(|track| track.selected).map_or(0, |at| at + 1);
        self.select(tracks.get(next).copied());
    }

    fn next_sound(&self) {
        let tracks = self.model.audio();
        if tracks.len() <= 1 { return self.say(tr!("There is only one audio track")) }
        let next = &tracks[tracks.iter().position(|track| track.selected).map_or(0, |at| at + 1) % tracks.len()];
        self.model.select_audio(next.id);
        self.say(tr!("Audio: %@", ToldTrack::all(&tracks).get(&next.id).map_or_else(|| next.name.clone(), ToldTrack::words)));
    }

    fn move_subtitles(&self, step: f64) {
        self.model.set_subtitle_delay(self.model.subtitle_delay() + step);
        let delay = self.model.subtitle_delay();
        let seconds = dates::decimals(delay.abs(), 1, 1);
        self.say(if delay == 0.0 { tr!("Subtitles on time") } else if delay < 0.0 { tr!("Subtitles %@ s earlier", seconds) } else { tr!("Subtitles %@ s later", seconds) });
    }

    // Loop

    /// The first time it starts here, then it ends here, and then there is none.
    fn mark_loop(&self) {
        if !self.model.is_ready() { return }
        match self.repeats.peek() {
            None => {
                self.repeats.set(Some(Loop::From(self.model.time())));
                self.say(tr!("The part starts here"));
            }
            Some(Loop::From(start)) => {
                let now = self.model.time();
                let (from, to) = (start.min(now), start.max(now));
                if to - from < 0.5 { return self.say(tr!("Too short to repeat")) }
                self.repeats.set(Some(Loop::Between(from, to)));
                self.model.seek(from);
                self.say(tr!("Repeating this part"));
            }
            Some(Loop::Between(..)) => {
                self.repeats.set(None);
                self.say(tr!("No longer repeating"));
            }
        }
    }

    /// Goes back at the loop's end. Someone who has moved the film out of it isn't pulled in again.
    /// Ask with every change of the film's time while there is a loop, and only then.
    pub fn plays(&self, time: f64) {
        if let Some(Loop::Between(from, to)) = self.repeats.peek() && time >= to && time < to + 2.0 && !self.model.is_paused() { self.model.seek(from) }
    }
}

/// Without holding on to what it is in: it may put something else there.
fn call(act: &Call) {
    let act = act.borrow().clone();
    act();
}

fn skipped(shown: &Option<Shown>, way: i64) -> Option<i64> { if let Some(Shown::Skipped(sum)) = shown && sum.signum() == way { Some(*sum) } else { None } }
