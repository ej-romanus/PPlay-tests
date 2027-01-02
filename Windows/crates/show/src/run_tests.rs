//! Films, clocks and displays that are only numbers, in a time that goes as fast as the processor can.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use pplay_reel::{Colour, Fields, Layout, Pixels, Planes, StaticLight};

use super::*;
use crate::pace::Reading;

const FILM: f64 = 24000.0 / 1001.0;

fn frame(at: f64, length: f64, serial: Serial) -> Arc<Frame> {
    let layout = Layout { bits: 8, is_low: true, smaller: (1, 1), is_paired: false, is_grey: false };
    Arc::new(Frame {
        at, length, serial, pixels: Pixels::Memory(Planes { layout, planes: Vec::new(), keeps: Box::new(()) }), size: (1920, 800), from: (0, 0), dot: 1.0, turns: 0, is_mirrored: false,
        colour: Colour::default(), light: StaticLight::default(), plus: None, dolby: None, layer: None, fields: Fields::None, is_key: true,
    })
}

/// The sound: where it is, and how fast.
struct Sound { start: Instant, now: AtomicU64, since: AtomicU64, from: AtomicU64, factor: AtomicU64, moves: AtomicBool, serial: AtomicU32, refuses: AtomicBool }
impl Sound {
    fn heard(&self) -> f64 {
        let (now, since) = (self.now.load(Relaxed), self.since.load(Relaxed));
        f64::from_bits(self.from.load(Relaxed)) + if self.moves.load(Relaxed) { (now - since) as f64 / SECOND * f64::from_bits(self.factor.load(Relaxed)) } else { 0.0 }
    }
    fn note(&self) { let heard = self.heard(); self.from.store(heard.to_bits(), Relaxed); self.since.store(self.now.load(Relaxed), Relaxed) }
    fn go(&self, at: f64, moves: bool, serial: Serial) { self.note(); self.from.store(at.to_bits(), Relaxed); self.moves.store(moves, Relaxed); self.serial.store(serial, Relaxed) }
}
struct Hears(Arc<Sound>);
impl Clock for Hears {
    fn read(&self) -> Reading {
        let sound = &self.0;
        Reading { at: sound.heard(), when: sound.start + Duration::from_nanos(sound.now.load(Relaxed) * 100), speed: 1.0, moves: sound.moves.load(Relaxed), serial: sound.serial.load(Relaxed) }
    }
    fn lock_to(&self, factor: f64) -> bool {
        if self.0.refuses.load(Relaxed) && factor != 1.0 { return false }
        self.0.note();
        self.0.factor.store(factor.to_bits(), Relaxed);
        true
    }
}

/// What came to the display: the picture's time, and the refresh.
#[derive(Default)]
struct Seen { shown: Vec<(f64, i64)>, draws: usize, prepared: usize, words: usize, plays: Vec<bool> }
struct Made { now: Rc<Cell<Tick>>, seen: Rc<RefCell<Seen>>, hertz: f64, is_new: bool, drawn: f64, number: u32, last: Option<(u32, Tick)>, slot: i64, takes: Tick, room_at: Tick, is_lost: Rc<Cell<bool>>,
              fails: Rc<Cell<bool>>, again: Rc<Cell<u32>> }
impl Screen for Made {
    type Change = ();
    fn change(&mut self, _: ()) -> bool { self.is_lost.set(false); true }
    fn is_lost(&self) -> bool { self.is_lost.get() }
    fn display(&mut self, _: Tick) -> Option<f64> { std::mem::take(&mut self.is_new).then_some(self.hertz) }
    fn plays(&mut self, plays: bool) { self.seen.borrow_mut().plays.push(plays) }
    fn has_room(&mut self) -> bool { self.now.get() >= self.room_at }
    fn prepare(&mut self, _: &Arc<Frame>) { self.seen.borrow_mut().prepared += 1 }
    fn draw(&mut self, frame: &Arc<Frame>, words: Option<&Sheet>) -> Result<bool, Fault> {
        if self.is_lost.get() { return Err(Fault::Lost) }
        if self.fails.replace(false) { return Err(Fault::Other("made up".into())) }
        self.now.set(self.now.get() + 3000);
        self.drawn = frame.at;
        let mut seen = self.seen.borrow_mut();
        seen.draws += 1;
        seen.words += words.is_some() as usize;
        Ok(self.again.replace(self.again.get().saturating_sub(1)) > 0)
    }
    fn present(&mut self, _: bool) -> Result<u32, Fault> {
        if self.is_lost.get() { return Err(Fault::Lost) }
        let period = SECOND / self.hertz;
        self.slot = (((self.now.get() + self.takes) as f64 / period).ceil() as i64).max(self.slot + 1);
        self.number += 1;
        let at = (self.slot as f64 * period) as Tick;
        // Two may wait.
        (self.last, self.room_at) = (Some((self.number, at)), at - period as Tick);
        self.seen.borrow_mut().shown.push((self.drawn, self.slot));
        Ok(self.number)
    }
    fn seen(&mut self, _: f64) -> Option<(u32, Tick)> { self.last.filter(|last| last.1 <= self.now.get()) }
    fn took(&mut self) -> Option<Tick> { Some(self.takes) }
}

struct Hall { stand: Stand<Made>, now: Rc<Cell<Tick>>, sound: Arc<Sound>, seen: Rc<RefCell<Seen>>, told: Arc<Mutex<Vec<String>>>, lane: Lane<Arc<Frame>>, stop: Stop, next: usize, fps: f64, count: usize,
              lost: Rc<Cell<bool>>, fails: Rc<Cell<bool>>, again: Rc<Cell<u32>>, steps: usize, board: Arc<Mutex<Report>> }
impl Hall {
    fn new(fps: f64, hertz: f64, count: usize) -> Hall {
        let start = Instant::now();
        let (now, seen, told) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(Seen::default())), Arc::new(Mutex::new(Vec::new())));
        let again = Rc::new(Cell::new(0));
        let (lost, fails) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let made = Made { now: now.clone(), seen: seen.clone(), hertz, is_new: true, drawn: 0.0, number: 0, last: None, slot: 0, takes: 20_000, room_at: 0, is_lost: lost.clone(), fails: fails.clone(), again: again.clone() };
        let (bell, board) = (Arc::new(Bell::new()), Arc::new(Mutex::new(Report::default())));
        let mut stand = Stand::new(made, Epoch(start), bell, board.clone(), Box::new({ let told = told.clone(); move |news| held(&told).push(format!("{news:?}")) }));
        let stop = Stop::new();
        let lane = Lane::of(&stop, 3);
        let sound = Arc::new(Sound { start, now: 0.into(), since: 0.into(), from: 0f64.to_bits().into(), factor: 1f64.to_bits().into(), moves: false.into(), serial: 0.into(), refuses: false.into() });
        stand.order(Order::Film(Some(Film { pictures: lane.clone(), stop: stop.clone(), clock: Box::new(Hears(sound.clone())), words: None, length: 1.0 / fps })), 0);
        Hall { stand, now, sound, seen, told, lane, stop, next: 0, fps, count, lost, fails, again, steps: 0, board }
    }
    fn feed(&mut self) {
        while !self.stop.is_on() && self.lane.len() < 3 && self.next < self.count {
            self.lane.give(self.stop.serial(), frame(self.next as f64 / self.fps, 1.0 / self.fps, self.stop.serial())).unwrap();
            self.next += 1;
        }
        if self.next == self.count { self.lane.end(self.stop.serial()) }
    }
    fn set(&self, now: Tick) { self.now.set(now); self.sound.now.store(now as u64, Relaxed) }
    /// Lets so many seconds pass.
    fn run(&mut self, seconds: f64) {
        let until = self.now.get() + (seconds * SECOND) as Tick;
        loop {
            self.feed();
            let (now, sound) = (self.now.clone(), self.sound.clone());
            let wait = self.stand.step(|| { sound.now.store(now.get() as u64, Relaxed); now.get() });
            self.steps += 1;
            let room = self.stand.screen.room_at;
            let mut next = wait.until.unwrap_or(until).min(until);
            if wait.room { next = next.min(room.max(self.now.get() + 1)) }
            if next >= until { self.set(until.max(self.now.get())); return }
            // Nobody wakes earlier than asked, and the last ones sleep a little longer.
            self.set(next.max(self.now.get()) + 700);
        }
    }
    fn order(&mut self, order: Order<()>) { let now = self.now.get(); self.stand.order(order, now) }
    fn shown(&self) -> Vec<(f64, i64)> { self.seen.borrow().shown.clone() }
    fn told(&self) -> Vec<String> { std::mem::take(&mut held(&self.told)) }
}

#[test]
fn one_draw_and_one_handing_over_for_each_picture() {
    for (fps, hertz, stays) in [(FILM, 120.0, 5), (FILM, 144.0, 6), (25.0, 50.0, 2), (60000.0 / 1001.0, 60.0, 1), (24.0, 24.0, 1)] {
        let mut hall = Hall::new(fps, hertz, 1 << 20);
        hall.run(0.2);
        // The first one is there before the sound begins.
        assert_eq!((hall.shown().len(), hall.told()), (1, vec!["First { serial: 0, at: 0.0 }".to_string()]));
        hall.order(Order::Play(true));
        hall.sound.go(0.0, true, 0);
        hall.run(1.0);
        let (begins, steps) = (hall.shown().len(), hall.steps);
        hall.run(60.0);
        let shown = hall.shown();
        let pictures = shown.len() - begins;
        assert!((pictures as f64 - 60.0 * fps).abs() < 5.0, "{fps} {hertz} {pictures}");
        assert!(shown[begins..].windows(2).all(|two| two[1].1 - two[0].1 == stays), "{fps} {hertz}");
        assert!(shown.windows(2).all(|two| two[1].0 > two[0].0));
        let seen = hall.seen.borrow();
        assert_eq!(seen.draws, shown.len());
        // It sleeps in between: no more than two wakeups for a picture.
        assert!((hall.steps - steps) as f64 <= pictures as f64 * 2.05, "{fps} {hertz}: {} for {pictures}", hall.steps - steps);
        let report = *held(&hall.board);
        assert!(report.tally.drops == 0 && report.tally.late == 0 && report.tally.uneven == 0 && report.starved == 0, "{report:?}");
    }
}

#[test]
fn nothing_is_drawn_while_it_is_paused() {
    let mut hall = Hall::new(FILM, 60.0, 1 << 20);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(2.0);
    hall.sound.go(hall.sound.heard(), false, 0);
    hall.order(Order::Play(false));
    hall.run(0.1);
    let (shown, steps) = (hall.shown(), hall.steps);
    hall.run(600.0);
    assert_eq!((hall.shown(), hall.steps - steps), (shown.clone(), 1), "it sleeps for ten minutes");
    // Another look, and the same picture once more.
    hall.order(Order::Again);
    hall.run(1.0);
    assert_eq!(hall.shown().len(), shown.len() + 1);
    assert_eq!(hall.shown().last().unwrap().0, shown.last().unwrap().0);
    // A look that is being made ready meanwhile.
    hall.again.set(3);
    hall.order(Order::Again);
    hall.run(1.0);
    assert_eq!(hall.shown().len(), shown.len() + 5);
    // Picture by picture.
    hall.told();
    hall.order(Order::Step(1));
    hall.run(0.2);
    hall.order(Order::Step(2));
    hall.run(0.5);
    let after = hall.shown();
    assert_eq!(after.len(), shown.len() + 8);
    assert!(((after[after.len() - 1].0 - shown.last().unwrap().0) * FILM - 3.0).abs() < 1e-6);
    assert!(hall.told().iter().all(|told| told.starts_with("Stepped")));
    // And on it goes, without what was missed meanwhile counting as left out.
    hall.sound.go(after.last().unwrap().0, true, 0);
    hall.order(Order::Play(true));
    hall.run(3.0);
    assert!(held(&hall.board).tally.drops == 0 && hall.shown().len() > after.len() + 65);
}

#[test]
fn a_jump_shows_its_first_picture_at_once() {
    let mut hall = Hall::new(FILM, 60.0, 1 << 20);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(2.0);
    hall.told();
    for to in [2400usize, 24, 90000] {
        let serial = hall.stop.jumps();
        hall.next = to;
        let before = hall.shown().len();
        // The sound still is where it was.
        hall.run(0.06);
        let at = to as f64 / FILM;
        assert_eq!(hall.shown().len(), before + 1);
        assert_eq!(hall.told(), vec![format!("First {{ serial: {serial}, at: {at:?} }}")]);
        hall.sound.go(at, true, serial);
        hall.run(1.0);
        let shown = hall.shown();
        assert!((23..=25).contains(&(shown.len() - before)), "{}", shown.len() - before);
        assert!(shown[before..].windows(2).all(|two| ((two[1].0 - two[0].0) * FILM - 1.0).abs() < 1e-3));
    }
}

#[test]
fn what_nobody_sees_is_not_drawn() {
    let mut hall = Hall::new(FILM, 60.0, 1 << 20);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(2.0);
    hall.order(Order::Hide(true));
    let (shown, steps) = (hall.shown().len(), hall.steps);
    hall.run(60.0);
    assert_eq!(hall.shown().len(), shown);
    assert!(hall.steps - steps < 800, "{}", hall.steps - steps);
    hall.order(Order::Hide(false));
    hall.run(0.1);
    // It is there again at once, where the sound is.
    let (back, heard) = (hall.shown(), hall.sound.heard());
    assert!(back.len() > shown && (back[shown].0 - heard).abs() < 0.2, "{} {heard}", back[shown].0);
    hall.run(5.0);
    assert_eq!(held(&hall.board).tally.drops, 0);
}

#[test]
fn the_end_is_told_once_and_not_while_paused() {
    let mut hall = Hall::new(25.0, 60.0, 50);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(1.97);
    hall.sound.go(hall.sound.heard(), false, 0);
    hall.order(Order::Play(false));
    hall.run(5.0);
    assert!(!hall.told().iter().any(|told| told.starts_with("Ended")));
    hall.order(Order::Play(true));
    hall.sound.go(1.97, true, 0);
    hall.run(5.0);
    assert_eq!(hall.told(), vec!["Ended(0)".to_string()]);
    assert_eq!(hall.shown().len(), 50);
    // Back to the beginning.
    hall.stop.jumps();
    hall.next = 0;
    hall.sound.go(0.0, true, 1);
    hall.run(3.0);
    assert!(hall.told().last().is_some_and(|told| told == "Ended(1)") && hall.shown().len() >= 99);
}

#[test]
fn a_lost_card_and_a_picture_that_fails() {
    let mut hall = Hall::new(FILM, 60.0, 1 << 20);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(1.0);
    hall.fails.set(true);
    hall.run(1.0);
    assert_eq!(held(&hall.board).tally.drops, 1);
    hall.told();
    hall.lost.set(true);
    hall.run(1.0);
    assert_eq!(hall.told(), vec!["Lost".to_string()]);
    let before = hall.shown().len();
    hall.order(Order::Change(()));
    hall.run(1.0);
    // What had piled up was late by then, and for a moment there was nothing.
    assert!(hall.shown().len() > before + 20 && hall.told().iter().all(|one| one.starts_with("Starved")));
}

/// A decoder that needs `each` seconds for a picture.
fn slowly(each: f64) -> (usize, f64) {
    let mut hall = Hall::new(FILM, 60.0, 0);
    // It is given by hand here.
    hall.next = 1;
    hall.order(Order::Play(true));
    hall.lane.give(0, frame(0.0, 1.0 / FILM, 0)).unwrap();
    hall.run(0.1);
    hall.sound.go(0.0, true, 0);
    // The first ones come in a bunch, and then it falls behind.
    for number in 1..200 {
        hall.lane.give(0, frame(number as f64 / FILM, 1.0 / FILM, 0)).unwrap();
        hall.run(each);
    }
    let all = hall.shown();
    (all.len(), all.last().unwrap().0)
}
#[test]
fn a_decoder_that_is_too_slow_is_seen_all_the_same() {
    for each in [0.045, 0.06, 0.11] {
        let (shown, last) = slowly(each);
        assert!(shown > 190 && last > 8.0, "{shown} of 200 with {each}, up to {last}");
    }
}

#[test]
fn a_receiver_that_takes_the_sound_as_it_is() {
    let mut hall = Hall::new(FILM, 60.0, 1 << 20);
    hall.sound.refuses.store(true, Relaxed);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(60.0);
    let report = *held(&hall.board);
    assert!(!report.is_locked && report.factor == 1.0 && report.tally.drops == 0 && f64::from_bits(hall.sound.factor.load(Relaxed)) == 1.0);
}

#[test]
fn the_factor_goes_back_with_the_film() {
    let mut hall = Hall::new(FILM, 60.0, 1 << 20);
    hall.order(Order::Play(true));
    hall.sound.go(0.0, true, 0);
    hall.run(5.0);
    assert!(f64::from_bits(hall.sound.factor.load(Relaxed)) != 1.0);
    hall.stop.turn_on();
    hall.run(0.1);
    assert_eq!(f64::from_bits(hall.sound.factor.load(Relaxed)), 1.0);
    assert_eq!(hall.seen.borrow().plays.last(), Some(&false));
    let steps = hall.steps;
    hall.run(60.0);
    assert_eq!(hall.steps - steps, 1);
}

/// The whole thing with its thread, in real time.
#[test]
fn a_thread_of_its_own() {
    let (stop, seen, told) = (Stop::new(), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    let show = crate::screen::Counting::show(100.0, { let seen = seen.clone(); move |frame, _| held(&seen).push((frame.at, Instant::now())) },
                                             { let told = told.clone(); move |news| held(&told).push(format!("{news:?}")) }).unwrap();
    let (lane, watch) = (Lane::of(&stop, 4), crate::pace::Watch::new());
    let feed = show.feed(&lane);
    show.set_film(Some(Film { pictures: lane, stop: stop.clone(), clock: Box::new(watch.clone()), words: None, length: 0.02 }));
    let giver = std::thread::spawn(move || { for number in 0..60 { if feed.give(frame(number as f64 * 0.02, 0.02, 0)).is_err() { return } } feed.end(0) });
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(held(&seen).len(), 1);
    show.play(true);
    watch.play(true);
    show.ring();
    giver.join().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let seen = held(&seen).clone();
    assert!(seen.len() + show.report().tally.drops as usize == 60 && seen.len() > 40, "{} {:?}", seen.len(), show.report());
    assert!(held(&told).last().is_some_and(|told| told == "Ended(0)"), "{told:?}");
    let begins = Instant::now();
    drop(show);
    assert!(begins.elapsed() < Duration::from_millis(50));
}
