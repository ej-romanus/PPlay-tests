//! The cases and numbers of Tests/TouchTests.swift, and what TouchAreaTests.swift says about keys and the second button.

use super::*;
use crate::player::sleep::{SleepChoice, SleepTimer};
use crate::player::tracks::{TrackLabel, TrackOrder};
use crate::player::{Chapter, PlaybackSettings, PlayerButton, PlayerTrack};
use pplay_base::Settings;
use pplay_draw::geom::{point, rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn near(one: f64, other: f64) -> bool { (one - other).abs() < 0.0001 }

// What a finger is about to do

#[test]
fn waits_until_it_is_clear() {
    let begins = |x, y, part, levels| Swipe::begins(x, y, part, levels, false);
    assert_eq!(begins(5.0, 5.0, 0.2, true), None);
    assert_eq!(begins(20.0, 6.0, 0.2, true), Some(Swipe::Across));
    assert_eq!(begins(5.0, -20.0, 0.2, true), Some(Swipe::Brightness));
    assert_eq!(begins(5.0, -20.0, 0.8, true), Some(Swipe::Volume));
    assert_eq!(begins(5.0, -20.0, 0.8, false), None);
    // Nearly slanted could be either.
    assert_eq!(begins(18.0, 20.0, 0.8, true), None);
}

/// Down in the middle third closes the film, and up does nothing there. Everything else is as it was.
#[test]
fn only_down_in_the_middle_leaves() {
    let begins = |x, y, part| Swipe::begins(x, y, part, true, true);
    for part in [0.5, 0.35, 0.65] { assert_eq!(begins(3.0, 20.0, part), Some(Swipe::Away)) }
    assert_eq!(Swipe::begins(3.0, 20.0, 0.5, false, true), Some(Swipe::Away));
    assert!(begins(3.0, -20.0, 0.45).is_none() && begins(3.0, -20.0, 0.55).is_none());
    assert_eq!(Swipe::begins(3.0, -20.0, 0.55, true, false), Some(Swipe::Volume));
    assert_eq!(Swipe::begins(3.0, -20.0, 0.5, false, true), None);
    assert!(begins(3.0, 20.0, 0.2) == Some(Swipe::Brightness) && begins(3.0, 20.0, 0.8) == Some(Swipe::Volume));
    assert_eq!(Swipe::begins(3.0, 20.0, 0.8, false, true), None);
    assert_eq!(begins(18.0, 20.0, 0.5), None);
    assert_eq!(begins(20.0, 15.0, 0.5), Some(Swipe::Across));
    assert_eq!(Swipe::begins(3.0, 20.0, 0.55, true, false), Some(Swipe::Volume), "as before, when a panel is open");
}

#[test]
fn leaves_from_a_clear_point() {
    assert!(!Swipe::leaves(150.0, 0.0) && Swipe::leaves(160.0, 0.0));
    assert!(Swipe::leaves(60.0, 600.0), "a flick");
    assert!(!Swipe::leaves(20.0, 900.0), "a short one by accident");
    assert!(!Swipe::leaves(200.0, -400.0), "thought better of it");
    assert!(Swipe::scale(0.0) == 1.0 && Swipe::scale(-50.0) == 1.0 && near(Swipe::scale(900.0), 0.86));
    assert!(Swipe::follows(80.0) == 80.0 && Swipe::follows(-30.0) == -10.0);
    // On its way back it is as fast as the finger was, whichever way that went.
    assert!(Swipe::carries_on(-300.0, 100.0) == 3.0 && Swipe::carries_on(300.0, 100.0) == -3.0);
    assert!(Swipe::carries_on(-5000.0, 20.0) == 10.0 && Swipe::carries_on(900.0, 4.0) == 0.0);
}

#[test]
fn leaves_the_edges_to_the_system() {
    let area = rect(0.0, 0.0, 800.0, 400.0);
    assert!(Swipe::is_free(point(400.0, 200.0), area));
    assert!(!Swipe::is_free(point(8.0, 200.0), area) && !Swipe::is_free(point(400.0, 395.0), area));
}

#[test]
fn stays_in_the_film() {
    assert_eq!(Swipe::place(100.0, 400.0, 800.0, 3600.0), 160.0);
    assert_eq!(Swipe::place(10.0, -400.0, 800.0, 3600.0), 0.0);
    assert_eq!(Swipe::place(3590.0, 400.0, 800.0, 3600.0), 3600.0);
    assert_eq!(Swipe::level(0.5, -55.0), 0.75);
    assert_eq!(Swipe::level(0.5, 500.0), 0.0);
}

#[test]
fn the_picture_follows_two_fingers() {
    let (whole, full) = (Pinch::new(1.4, false), Pinch::new(1.4, true));
    assert!(whole.scale(1.2) == 1.2 && whole.end(true) == 1.4 && whole.end(false) == 1.0);
    assert!(full.scale(0.8) == 0.8 && near(full.end(false), 1.0 / 1.4) && full.end(true) == 1.0);
    // A third of the way past the ends, and not far.
    assert!(near(whole.scale(1.7), 1.5) && near(whole.scale(0.7), 0.9));
    assert!(near(whole.scale(9.0), 1.6) && near(full.scale(1.3), 1.1));
    // To the nearer end, or on with a flick.
    assert!(!whole.ends(1.15, 0.0) && whole.ends(1.25, 0.0) && whole.ends(1.15, 1.0) && !whole.ends(1.25, -1.0));
    assert!(full.ends(0.9, 0.0) && !full.ends(0.8, 0.0));
    // A wide film on an upright iPhone.
    assert!(Pinch::new(5.0, false).ends(1.4, 0.0) && !Pinch::new(5.0, true).ends(0.7, 0.0));
    // Caught while it was still on its way.
    assert!(near(Pinch { start: 1.2, ..Pinch::new(1.4, false) }.scale(1.1), 1.32));
}

#[test]
fn a_film_of_the_screens_shape_only_gives_way() {
    let pinch = Pinch::new(1.01, false);
    assert!(near(pinch.scale(3.0), 1.06) && near(pinch.scale(0.1), 0.94));
    assert!(pinch.end(true) == 1.0 && pinch.end(false) == 1.0);
    assert!(!pinch.ends(1.1, 0.0) && pinch.ends(1.2, 0.0));
    let close = Pinch::new(1.04, false);
    assert!(!close.ends(1.03, 0.0) && close.ends(1.06, 0.0), "a tremble changes nothing");
}

#[test]
fn a_level_gives_way_at_its_ends() {
    assert_eq!(Swipe::past(0.5, -55.0), 0.0);
    assert!(near(Swipe::past(0.5, -132.0), 22.0) && near(Swipe::past(0.5, 132.0), -22.0));
    assert!(Swipe::gives(0.0) == 0.0 && Swipe::gives(-60.0) == Swipe::gives(60.0));
    assert!(Swipe::gives(30.0) > 3.0 && Swipe::gives(5000.0) <= 8.0);
    let mut stop = EndStop::new(0.5);
    let felt = [0.9, 1.0, 1.0, 0.97, 1.0, 0.9, 1.0, 0.02, 0.0].map(|level| stop.reaches(level));
    assert_eq!(felt, [false, true, false, false, false, false, true, false, false]);
    assert!(!EndStop::new(1.0).reaches(1.0), "it was there already");
}

#[test]
fn skips_only_at_the_sides() { assert_eq!([0.1, 0.5, 0.9].map(Swipe::side), [Some(-1), None, Some(1)]) }

/// As in most players on the Mac: up is louder, and across moves the film.
#[test]
fn a_wheel_is_keys() {
    let mut wheel = ScrollKeys::default();
    assert_eq!(wheel.keys(0.0, 1.0, false), Some((FilmKey::Louder, 1)));
    assert_eq!(wheel.keys(0.0, -0.1, false), Some((FilmKey::Quieter, 1)));
    assert_eq!(wheel.keys(2.0, 0.0, false), Some((FilmKey::Forward, 2)));
    assert_eq!(wheel.keys(0.0, -30.0, false), Some((FilmKey::Quieter, 3)));
    assert_eq!(wheel.keys(0.0, 0.0, false), None);
    // One without notches says much smaller steps.
    assert_eq!(wheel.keys(0.0, 10.0, true), None);
    assert_eq!(wheel.keys(1.0, 10.0, true), Some((FilmKey::Louder, 1)));
    assert_eq!(wheel.keys(0.0, 10.0, true), None);
    assert_eq!(wheel.keys(-95.0, 0.0, true), Some((FilmKey::Back, 1)));
}

#[test]
fn every_key_does_one_thing() {
    let mut seen = Vec::new();
    for key in FilmKey::ALL.iter().flat_map(|key| key.keys()) {
        assert!(!seen.contains(key), "{key:?}");
        seen.push(*key);
    }
    assert_eq!(FilmKey::of(KeyCap::Letter('k')), Some(FilmKey::Play));
    assert_eq!(FilmKey::of(KeyCap::Letter('q')), None);
    assert_eq!(['0', '7', 'k'].map(|letter| FilmKey::tenth(KeyCap::Letter(letter))), [Some(0), Some(7), None]);
}

// A film to touch

#[derive(Default)]
struct StandInLevels { brightness: Cell<Option<f64>>, volume: Cell<Option<f64>>, opened: Cell<i64>, closed: Cell<i64> }

impl Levels for StandInLevels {
    fn brightness(&self) -> Option<f64> { self.brightness.get() }
    fn set_brightness(&self, level: f64) { self.brightness.set(Some(level)) }
    fn volume(&self) -> Option<f64> { self.volume.get() }
    fn set_volume(&self, level: f64) { self.volume.set(Some(level)) }
    fn open(&self) { self.opened.set(self.opened.get() + 1) }
    fn close(&self) { self.closed.set(self.closed.get() + 1) }
}

/// Does at once what it is told, and remembers it.
struct StandIn {
    time: Cell<f64>, paused: Cell<bool>, speed: Cell<f64>, volume: Cell<f64>, fills: Cell<bool>, delay: Cell<f64>, chosen: Cell<i64>,
    chapters: RefCell<Vec<Chapter>>, subtitles: RefCell<Vec<PlayerTrack>>, seeks: RefCell<Vec<f64>>, volumes: RefCell<Vec<f64>>, steps: RefCell<Vec<i64>>,
}

impl StandIn {
    fn goes(&self, to: f64) {
        self.time.set(to);
        self.seeks.borrow_mut().push(to);
    }
    fn show(&self, tracks: Vec<PlayerTrack>) { *self.subtitles.borrow_mut() = tracks }
}

impl TouchedFilm for StandIn {
    fn time(&self) -> f64 { self.time.get() }
    fn duration(&self) -> f64 { 3600.0 }
    fn is_ready(&self) -> bool { true }
    fn takes_skips(&self) -> bool { true }
    fn is_landing(&self) -> bool { false }
    fn is_paused(&self) -> bool { self.paused.get() }
    fn toggle_play(&self) { self.paused.set(!self.paused.get()) }
    fn skip(&self, seconds: f64) { self.goes((self.time.get() + seconds).clamp(0.0, 3600.0)) }
    fn drag(&self, to: f64) { self.goes(to) }
    fn seek(&self, to: f64) { self.goes(to) }
    fn step(&self, way: i64) { self.paused.set(true); self.steps.borrow_mut().push(way) }
    fn speed(&self) -> f64 { self.speed.get() }
    fn set_speed(&self, speed: f64) { self.speed.set(speed) }
    fn volume(&self) -> f64 { self.volume.get() }
    fn set_volume(&self, volume: f64) { self.volume.set(volume); self.volumes.borrow_mut().push(volume) }
    fn fills(&self) -> bool { self.fills.get() }
    fn set_fills(&self, fills: bool) { self.fills.set(fills) }
    fn chapters(&self) -> Vec<Chapter> { self.chapters.borrow().clone() }
    fn audio(&self) -> Vec<PlayerTrack> { Vec::new() }
    fn select_audio(&self, _: i64) {}
    fn subtitles(&self) -> Vec<PlayerTrack> { self.subtitles.borrow().clone() }
    fn listed_subtitles(&self) -> Vec<PlayerTrack> { TrackOrder::listed(&self.subtitles.borrow()).into_iter().cloned().collect() }
    fn order_of_subtitles(&self) -> Vec<i64> { self.subtitles.borrow().iter().map(|track| track.id).collect() }
    fn readable_subtitles(&self) -> Option<PlayerTrack> { self.subtitles.borrow().first().cloned() }
    fn select_subtitles(&self, id: i64) { self.chosen.set(id) }
    fn subtitle_delay(&self) -> f64 { self.delay.get() }
    fn set_subtitle_delay(&self, delay: f64) { self.delay.set(delay) }
    fn picture_name(&self) -> Option<String> { None }
    fn show_original_briefly(&self) {}
    fn toggle_small_window(&self) -> bool { false }
}

fn playing() -> (Rc<StandIn>, Rc<StandInLevels>, Rc<Fingers>) {
    Settings::alone();
    let film = Rc::new(StandIn {
        time: Cell::new(600.0), paused: Cell::new(false), speed: Cell::new(1.0), volume: Cell::new(1.0), fills: Cell::new(false), delay: Cell::new(0.0), chosen: Cell::new(-1),
        chapters: RefCell::default(), subtitles: RefCell::default(), seeks: RefCell::default(), volumes: RefCell::default(), steps: RefCell::default(),
    });
    let levels = Rc::new(StandInLevels { brightness: Cell::new(Some(0.5)), volume: Cell::new(Some(0.5)), ..StandInLevels::default() });
    let fingers = Fingers::new(film.clone(), Some(levels.clone()), false);
    (film, levels, fingers)
}

fn count(on: impl FnOnce(Box<dyn Fn()>)) -> Rc<Cell<i64>> {
    let count = Rc::new(Cell::new(0));
    let one = count.clone();
    on(Box::new(move || one.set(one.get() + 1)));
    count
}

fn word(text: &str) -> Option<Shown> { Some(Shown::Word(text.into())) }

#[test]
fn adds_up_the_taps() {
    let (film, _, fingers) = playing();
    let step = PlaybackSettings::skip_step();
    assert!(!fingers.tapped(0.9));       // for the controls
    fingers.tapped_twice(0.9);
    assert!(fingers.is_skipping(0.8) && !fingers.is_skipping(0.1));
    assert!(fingers.tapped(0.9));
    assert_eq!(fingers.shown.peek(), Some(Shown::Skipped(step * 2)));
    assert_eq!(film.time(), 600.0 + (step * 2) as f64);
    // The other side starts anew.
    fingers.tapped_twice(0.1);
    assert_eq!(fingers.shown.peek(), Some(Shown::Skipped(-step)));
    assert_eq!(fingers.skipped(1), None);
    // The button in the menu, a key and a tap are one and the same.
    fingers.skip(-1, false);
    fingers.press(FilmKey::Back);
    assert_eq!(fingers.skipped(-1), Some(step * -3));
    assert_eq!(film.time(), 600.0 - step as f64);
}

#[test]
fn a_button_is_only_felt_once() {
    let (_, _, fingers) = playing();
    let felt = count(|act| fingers.on_feel(act));
    fingers.skip(1, false);
    assert_eq!(felt.get(), 0);
    fingers.skip(1, true);
    assert_eq!(felt.get(), 1);
}

#[test]
fn numbers_go_to_a_tenth_of_the_film() {
    let (film, _, fingers) = playing();
    fingers.jump(5);
    assert!(film.time() == 1800.0 && fingers.came_from.peek() == Some(600.0));
    fingers.jump(0);
    assert_eq!(*film.seeks.borrow(), [1800.0, 0.0]);
}

#[test]
fn a_held_button_needs_no_panel() {
    let ((film, _, fingers), sleep) = (playing(), SleepTimer::new());
    fingers.hold(PlayerButton::Speed, &sleep);
    assert_eq!(film.speed(), 1.5);
    film.set_speed(1.25);
    fingers.hold(PlayerButton::Speed, &sleep);
    assert!(film.speed() == 1.0 && fingers.shown.peek() == word("Speed 1×"));
    fingers.hold(PlayerButton::Speed, &sleep);
    assert_eq!(film.speed(), 1.25);
    film.show(vec![PlayerTrack { id: 1, name: "a".into(), selected: true, ..PlayerTrack::default() }]);
    fingers.hold(PlayerButton::Tracks, &sleep);
    assert_eq!(film.chosen.get(), 0);
    fingers.hold(PlayerButton::Sleep, &sleep);
    assert_eq!(sleep.choice.peek(), Some(SleepChoice::Minutes(30)));
    fingers.hold(PlayerButton::Sleep, &sleep);
    assert_eq!(sleep.choice.peek(), None);
    fingers.lock();
    fingers.hold(PlayerButton::Speed, &sleep);
    assert_eq!(film.speed(), 1.25);
}

#[test]
fn brightness_that_was_changed_elsewhere_stays() { assert!(ScreenLight::is_ours(0.42, 0.4) && !ScreenLight::is_ours(0.7, 0.4)) }

#[test]
fn goes_from_chapter_to_chapter() {
    let (film, _, fingers) = playing();
    fingers.press(FilmKey::NextChapter);
    assert_eq!(fingers.shown.peek(), word("No chapters here"));
    *film.chapters.borrow_mut() = vec![Chapter::new("One", 0.0, 590.0), Chapter::new("", 590.0, 2000.0), Chapter::new("Three", 2000.0, 3600.0)];
    fingers.press(FilmKey::NextChapter);
    assert!(film.time() == 2000.0 && fingers.shown.peek() == word("Three"));
    fingers.press(FilmKey::NextChapter);
    assert_eq!(film.time(), 2000.0, "it is the last one");
    // Its own start first is only for someone who is well into it.
    fingers.press(FilmKey::LastChapter);
    assert!(film.time() == 590.0 && fingers.shown.peek() == word("Chapter 2"));
    film.seek(700.0);
    fingers.press(FilmKey::LastChapter);
    assert_eq!(film.time(), 590.0);
    fingers.press(FilmKey::LastChapter);
    fingers.press(FilmKey::LastChapter);
    assert_eq!(film.time(), 0.0);
}

#[test]
fn pauses_in_the_middle() {
    let (film, _, fingers) = playing();
    fingers.tapped_twice(0.5);
    assert!(film.is_paused() && fingers.shown.peek() == Some(Shown::Paused(true)));
}

#[test]
fn moves_only_when_the_finger_lets_go() {
    let (film, _, fingers) = playing();
    fingers.swipe_begins(0.3, false);
    fingers.swipes(12.0, 0.0, 800.0);
    assert!(fingers.is_moving.peek());
    fingers.swipes(412.0, 30.0, 800.0);
    assert_eq!(fingers.shown.peek(), Some(Shown::Moving { from: 600.0, to: 660.0 }));
    assert!(film.seeks.borrow().is_empty());
    fingers.swipe_ends(true, 0.0);
    assert_eq!(*film.seeks.borrow(), [660.0]);
    assert!(!fingers.is_moving.peek() && fingers.came_from.peek() == Some(600.0));
    fingers.go_back();
    assert_eq!(*film.seeks.borrow(), [660.0, 600.0]);
    assert_eq!(fingers.came_from.peek(), None);
}

#[test]
fn stays_when_the_finger_comes_back() {
    let (film, _, fingers) = playing();
    fingers.swipe_begins(0.3, false);
    for x in [12.0, 300.0, 15.0] { fingers.swipes(x, 0.0, 800.0) }
    fingers.swipe_ends(true, 0.0);
    assert!(film.seeks.borrow().is_empty() && fingers.shown.peek().is_none());
}

#[test]
fn a_finger_taken_by_the_system_moves_nothing() {
    let (film, _, fingers) = playing();
    fingers.swipe_begins(0.3, false);
    for x in [12.0, 300.0] { fingers.swipes(x, 0.0, 800.0) }
    fingers.swipe_ends(false, 0.0);
    assert!(film.seeks.borrow().is_empty() && !fingers.is_moving.peek());
}

#[test]
fn changes_the_levels() {
    let (film, levels, fingers) = playing();
    fingers.swipe_begins(0.2, false);
    for y in [-12.0, -67.0] { fingers.swipes(0.0, y, 800.0) }
    fingers.swipe_ends(true, 0.0);
    assert!(levels.brightness() == Some(0.75) && levels.opened.get() == 0);
    fingers.swipe_begins(0.8, false);
    for y in [12.0, 67.0] { fingers.swipes(0.0, y, 800.0) }
    fingers.swipe_ends(true, 0.0);
    assert_eq!(levels.volume(), Some(0.25));
    assert_eq!((levels.opened.get(), levels.closed.get()), (1, 1));
    assert!(film.volumes.borrow().is_empty());
}

#[test]
fn a_film_is_swiped_away() {
    let (film, levels, fingers) = playing();
    let (left, felt) = (count(|act| fingers.on_leave(act)), count(|act| fingers.on_feel(act)));
    let swipe = |ways: &[f64], speed: f64, is_meant: bool, may_leave: bool| {
        fingers.swipe_begins(0.5, may_leave);
        for y in ways { fingers.swipes(0.0, *y, 800.0) }
        fingers.swipe_ends(is_meant, speed);
    };
    swipe(&[12.0, 100.0], 0.0, true, true);
    assert!(left.get() == 0 && felt.get() == 0 && !fingers.is_carried.peek());
    swipe(&[12.0, 200.0, 100.0, 200.0], 0.0, false, true);
    assert!(left.get() == 0 && felt.get() == 1, "the system took the finger");
    swipe(&[12.0, 80.0], 900.0, true, true);
    assert!(left.get() == 1 && fingers.is_carried.peek(), "nothing comes back while it closes");
    assert!(!film.is_paused() && levels.volume() == Some(0.5) && levels.brightness() == Some(0.5));
    swipe(&[12.0, 67.0], 0.0, true, false);
    assert!(left.get() == 1 && levels.volume() == Some(0.25));
}

#[test]
fn pinches_as_before_without_apples_picture() {
    let (film, _, fingers) = playing();
    fingers.pinch_begins(true);
    fingers.pinches(1.3);
    assert!(!fingers.is_carried.peek() && !film.fills());
    fingers.pinch_ends(1.3, 0.0, true);
    assert!(film.fills());
    fingers.pinch_begins(true);
    fingers.pinch_ends(0.95, 0.0, true);
    assert!(film.fills(), "too little");
    fingers.pinch_begins(true);
    fingers.pinch_ends(0.5, 0.0, false);
    assert!(film.fills());
}

#[test]
fn feels_the_end_of_a_level_once() {
    let (_, levels, fingers) = playing();
    let felt = count(|act| fingers.on_feel(act));
    fingers.swipe_begins(0.8, false);
    for y in [-12.0, -100.0, -130.0, -160.0, -190.0] { fingers.swipes(0.0, y, 800.0) }
    assert!(levels.volume() == Some(1.0) && felt.get() == 1);
    assert!(near(fingers.past.peek(), 68.0));
    fingers.swipe_ends(true, 0.0);
    assert_eq!(fingers.past.peek(), 0.0);
}

#[test]
fn turns_the_film_down_where_the_device_cant() {
    let (film, levels, fingers) = playing();
    levels.volume.set(None);
    fingers.swipe_begins(0.8, false);
    for y in [12.0, 122.0] { fingers.swipes(0.0, y, 800.0) }
    assert_eq!(*film.volumes.borrow(), [1.0, 0.5]);
}

#[test]
fn holds_for_double_speed() {
    let (film, _, fingers) = playing();
    film.set_speed(1.25);
    fingers.holds();
    assert_eq!(film.speed(), 2.0);
    fingers.lets_go();
    assert!(film.speed() == 1.25 && fingers.shown.peek().is_none());
    fingers.holds();
    fingers.holds_up(20.0);
    assert_eq!(fingers.shown.peek(), Some(Shown::Fast { stays: false }));
    fingers.holds_up(45.0);
    fingers.lets_go();
    assert_eq!(film.speed(), 2.0);
}

#[test]
fn doesnt_hold_while_paused() {
    let (film, _, fingers) = playing();
    film.paused.set(true);
    fingers.holds();
    assert!(film.speed() == 1.0 && fingers.shown.peek().is_none());
}

#[test]
fn a_locked_screen_takes_nothing() {
    let (film, _, fingers) = playing();
    fingers.lock();
    assert!(fingers.is_locked.peek() && fingers.shows_unlock.peek() && fingers.tapped(0.5));
    fingers.tapped_twice(0.9);
    fingers.holds();
    fingers.swipe_begins(0.5, false);
    fingers.swipes(100.0, 0.0, 800.0);
    fingers.toggle_play();
    assert!(film.seeks.borrow().is_empty() && !film.is_paused() && film.speed() == 1.0);
    fingers.unlock();
    assert!(!fingers.is_locked.peek() && !fingers.shows_unlock.peek());
}

#[test]
fn keys_change_the_film() {
    let (film, _, fingers) = playing();
    fingers.press(FilmKey::Faster);
    assert!(film.speed() == 1.25 && fingers.shown.peek() == word("Speed 1.25×"));
    fingers.press(FilmKey::Slower);
    fingers.press(FilmKey::Slower);
    assert_eq!(film.speed(), 0.75);
    fingers.press(FilmKey::Later);
    assert_eq!(film.subtitle_delay(), 0.1);
    fingers.press(FilmKey::Mute);
    assert_eq!(film.volume(), 0.0);
    fingers.press(FilmKey::Mute);
    assert_eq!(film.volume(), 1.0);
    fingers.press(FilmKey::Frame);
    assert!(film.is_paused() && *film.steps.borrow() == [1]);
    fingers.press(FilmKey::LastFrame);
    assert_eq!(*film.steps.borrow(), [1, -1]);
}

#[test]
fn turns_subtitles_off_and_on_again() {
    let (film, _, fingers) = playing();
    let say = |on: i64| film.show((1..=3).map(|id| PlayerTrack { id, name: id.to_string(), selected: id == on, ..PlayerTrack::default() }).collect());
    for (on, key, chosen) in [(2, FilmKey::Subtitles, 0), (0, FilmKey::Subtitles, 2), (2, FilmKey::Skip, 3), (3, FilmKey::Skip, 0)] {
        say(on);
        fingers.press(key);
        assert_eq!(film.chosen.get(), chosen);
    }
}

/// Add-ons can find hundreds of files, and each would be fetched on the way.
#[test]
fn the_key_for_subtitles_passes_over_those_of_addons() {
    let (film, _, fingers) = playing();
    let track = |id: i64, name: &str, language: &str, addon: Option<&str>| {
        PlayerTrack { id, name: name.into(), label: TrackLabel { addon: addon.map(str::to_owned), ..TrackLabel::new(language, "") }, ..PlayerTrack::default() }
    };
    let mut tracks = vec![track(1, "ara", "ara", None), track(2, "eng", "eng", None), track(3, "fre", "fre", None)];
    tracks.extend((4..=203).map(|id| track(id, "French", "fre", Some("Subs"))));
    let (mut seen, mut on) = (Vec::new(), 0);
    for _ in 0..4 {
        film.show(tracks.iter().map(|track| PlayerTrack { selected: track.id == on, ..track.clone() }).collect());
        fingers.press(FilmKey::Skip);
        on = film.chosen.get();
        seen.push(on);
    }
    assert_eq!(seen, [1, 2, 3, 0]);
}

#[test]
fn loops_between_two_places() {
    let (film, _, fingers) = playing();
    fingers.press(FilmKey::Loop);
    assert_eq!(fingers.repeats.peek(), Some(Loop::From(600.0)));
    fingers.press(FilmKey::Loop);
    assert_eq!(fingers.repeats.peek(), Some(Loop::From(600.0)));     // too short
    film.seek(610.0);
    fingers.press(FilmKey::Loop);
    assert_eq!(fingers.repeats.peek(), Some(Loop::Between(600.0, 610.0)));
    assert_eq!(film.time(), 600.0);
    fingers.plays(605.0);
    assert_eq!(*film.seeks.borrow(), [610.0, 600.0]);
    fingers.plays(610.2);
    assert_eq!(*film.seeks.borrow(), [610.0, 600.0, 600.0]);
    fingers.plays(900.0);      // moved out of it
    assert_eq!(film.seeks.borrow().len(), 3);
    fingers.press(FilmKey::Loop);
    assert_eq!(fingers.repeats.peek(), None);
}

// Keys and clicks

fn area() -> (Rc<FilmTouches>, Rc<RefCell<Vec<Act>>>) {
    let (_, _, fingers) = playing();
    let acts = Rc::new(RefCell::new(Vec::new()));
    let seen = acts.clone();
    let area = FilmTouches::new(fingers, move |act| seen.borrow_mut().push(act));
    area.takes_keys.set(true);
    (area, acts)
}

/// Whoever rests a finger on the space bar wants one pause.
#[test]
fn only_some_keys_repeat() {
    let (area, acts) = area();
    for key in [KeyCap::Space, KeyCap::Letter('f'), KeyCap::Letter('v'), KeyCap::Letter('p'), KeyCap::Letter('n'), KeyCap::Letter('5')] {
        area.pressed(key, true);
        assert!(acts.borrow().is_empty(), "{key:?}");
        area.pressed(key, false);
        assert!(!acts.borrow().is_empty(), "{key:?}");
        acts.borrow_mut().clear();
    }
    for key in [KeyCap::Left, KeyCap::Right] {
        area.pressed(key, true);
        assert!(!acts.borrow().is_empty(), "{key:?}");
        acts.borrow_mut().clear();
    }
}

/// A finger has no second button, but without this its taps counted as one and could open More instead of the controls.
#[test]
fn only_a_pointer_clicks_with_the_second_button() {
    let (area, _) = area();
    assert!(area.receives(Gesture::Second, 0.5, 1, Pointer::Mouse) && !area.receives(Gesture::Second, 0.5, 1, Pointer::Finger));
}
