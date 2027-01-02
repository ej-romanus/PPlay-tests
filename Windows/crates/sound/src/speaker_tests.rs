//! The speaker with a device that only counts, in a time of our own: a film of minutes passes at once, and the same way each time.

use std::f64::consts::PI;
use std::sync::atomic::AtomicUsize;

use pplay_reel::Place;

use super::*;
use crate::output::Played;

const RATE: u32 = 48000;

struct Room {
    speaker: Speaker, filler: Filler, stop: Stop, lane: Lane<Block>, played: Arc<Mutex<Played>>, news: Arc<Mutex<Vec<News>>>,
    now: Instant, begin: Instant, wakes: usize,
    /// What the decoder makes: where it is, where it ends, and whether anything comes.
    at: Seconds, end: Seconds, flows: bool, rate: u32, places: Arc<[Place]>, hole: (Seconds, Seconds),
    /// Every millisecond or so: the time, and where the clock said the film was.
    seen: Vec<(f64, f64, bool)>,
}
fn two() -> Arc<[Place]> { [Place::Left, Place::Right].into() }
/// A tone whose height says where in the film it is: it goes up by 100 Hz a second.
fn turns(at: Seconds) -> f64 { 200.0 * at + 50.0 * at * at }
fn sample(at: Seconds) -> f32 { (0.5 * (2.0 * PI * turns(at)).sin()) as f32 }

impl Room {
    fn new() -> Room {
        let stop = Stop::new();
        let (lane, speaker, news) = (Lane::of(&stop, 16), Speaker::quiet(), Arc::new(Mutex::new(vec![])));
        let now = Instant::now();
        let played = Arc::new(Mutex::new(Played::at(now, true)));
        let heard = news.clone();
        let mut filler =
            Filler::new(lane.clone(), &stop, speaker.shared.clone(), Box::new(Counting::with(played.clone())), Box::new(move |new| held(&heard).push(new)));
        // The one that stands in keeps to the same time.
        filler.stand_in = Counting::with(Arc::new(Mutex::new(Played::at(now, false))));
        Room {
            speaker,
            filler,
            stop,
            lane,
            played,
            news,
            now,
            begin: now,
            wakes: 0,
            at: 0.0,
            end: 1e9,
            flows: true,
            rate: RATE,
            places: two(),
            hole: (1e9, 1e9),
            seen: vec![],
        }
    }
    fn block(&self) -> Block {
        let (count, rate) = (1536, self.rate as f64);
        let samples = (0..count).flat_map(|i| std::iter::repeat_n(sample(self.at + i as f64 / rate), self.places.len())).collect();
        Block { at: self.at, serial: self.stop.serial(), rate: self.rate, places: self.places.clone(), samples }
    }
    fn feed(&mut self) {
        while self.flows && !self.lane.is_full() {
            if self.at >= self.end { self.lane.end(self.stop.serial()); return }
            if self.at >= self.hole.0 && self.at < self.hole.1 { self.at = self.hole.1 }
            let block = self.block();
            self.at += block.length();
            self.lane.give(block.serial, block).unwrap();
        }
    }
    fn pass(&mut self, time: Duration) {
        // In small steps, so that what the clock says can be looked at.
        let until = self.now + time;
        while self.now < until {
            self.now = until.min(self.now + Duration::from_millis(1));
            let read = self.speaker.clock().read_at(self.now);
            self.seen.push(((self.now - self.begin).as_secs_f64(), read.at, read.moves));
        }
        held(&self.played).now = Some(self.now);
        held(&self.filler.stand_in.played()).now = Some(self.now);
    }
    /// Lets so many seconds pass.
    fn run(&mut self, seconds: f64) {
        let until = self.now + Duration::from_secs_f64(seconds);
        while self.now < until {
            self.feed();
            self.wakes += 1;
            let left = until - self.now;
            match self.filler.step(self.now) {
                Wait::Over => return,
                Wait::Bell => self.pass(left),
                Wait::For(time) => self.pass(time.min(left)),
                Wait::Sound(time) => if self.lane.is_empty() { self.pass(time.min(left).min(Duration::from_millis(5))) }
                    else if let Ok(Taken::Item(block)) = self.lane.take(Duration::ZERO) { self.filler.waiting = Some(block) },
            }
        }
    }
    fn heard(&self) -> Vec<f32> { let mut played = held(&self.played); played.go_on(); played.heard.chunks_exact(2).map(|frame| frame[0]).collect() }
    fn clock(&self) -> f64 { self.speaker.clock().at(self.now) }
    fn has(&self, news: &News) -> usize { held(&self.news).iter().filter(|one| *one == news).count() }
    /// What is heard is where the clock is.
    #[track_caller]
    fn is_together(&self, heard: &[f32]) {
        let (sound, clock) = (moment_of(&heard[heard.len() - 1024..]) + 1024.0 / 48000.0, self.clock());
        assert!((sound - clock).abs() < 0.03, "heard {sound}, and the clock says {clock}");
    }
    fn jump(&mut self, to: Seconds) { let serial = self.stop.jumps(); self.at = to; self.speaker.jump(Some(to), serial) }
}
/// Which moment of the film a piece of the sound is from, by its height. Needs 1024 samples.
fn moment_of(x: &[f32]) -> f64 {
    // Crossings upwards, each between two samples.
    let cross: Vec<f64> =
        x.windows(2).enumerate().filter(|(_, two)| two[0] < 0.0 && two[1] >= 0.0).map(|(i, two)| i as f64 + (two[0] / (two[0] - two[1])) as f64).collect();
    if cross.len() < 2 {
        return f64::NAN;
    }
    let f = (cross.len() - 1) as f64 / (cross[cross.len() - 1] - cross[0]) * RATE as f64;
    // In the middle between the first and the last.
    (f - 200.0) / 100.0 - ((cross[cross.len() - 1] + cross[0]) / 2.0) / RATE as f64
}
fn most_step(x: &[f32]) -> f32 { x.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max) }

#[test]
fn a_film_plays_from_its_start_and_every_sample_is_its_own() {
    let mut room = Room::new();
    room.run(0.5);
    assert_eq!((room.has(&News::Ready(0)), room.clock(), held(&room.played).is_running()), (1, 0.0, false));
    room.speaker.play();
    room.wakes = 0;
    room.run(20.0);
    println!("awake {:.1} times a second", room.wakes as f64 / 20.0);
    assert!(room.wakes < 20 * 12, "{}", room.wakes);
    let heard = room.heard();
    assert!((heard.len() as f64 / 48000.0 - 20.0).abs() < 0.05);
    for (i, v) in heard.iter().enumerate().skip(1000) { assert!((v - sample(i as f64 / 48000.0)).abs() < 1e-6, "{i}") }
    assert!((room.clock() - 20.0).abs() < 0.003, "{}", room.clock());
    assert_eq!(held(&room.played).ran_dry, 0);
}
#[test]
fn the_clock_is_smooth_and_right() {
    let mut room = Room::new();
    // A device a little too fast, whose sound comes a fiftieth of a second after it was given.
    { let mut played = held(&room.played); played.drift = 3e-4; played.latency = 0.02; }
    room.speaker.play();
    room.run(30.0);
    let off: Vec<f64> = room.seen.iter().filter(|(time, _, _)| *time > 3.0).map(|(time, at, _)| at - time * 1.0003).collect();
    let (least, most) = off.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(most - least < 0.002, "{least} {most}");
    assert!((-0.03..-0.015).contains(&least), "{least}");
    // Never back, and never a leap.
    for two in room.seen.windows(2) {
        let (time, film) = (two[1].0 - two[0].0, two[1].1 - two[0].1);
        assert!(film >= 0.0 && film < time * 1.05 + 1e-4, "{two:?}")
    }
}
#[test]
fn a_pause_keeps_the_place_and_costs_nothing() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(2.0);
    room.speaker.pause();
    room.run(0.2);
    let (at, wakes) = (room.clock(), room.wakes);
    assert!(!room.speaker.clock().read_at(room.now).moves && !held(&room.played).is_running());
    room.run(600.0);
    assert!(room.wakes <= wakes + 1, "{}", room.wakes - wakes);
    assert_eq!(room.clock(), at);
    room.speaker.play();
    room.run(2.0);
    assert!((room.clock() - at - 2.0).abs() < 0.02);
    let heard = room.heard();
    assert!(most_step(&heard) < 0.05, "{}", most_step(&heard));
    room.is_together(&heard);
}
#[test]
fn a_jump_is_there_at_once_and_plays_what_is_there() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(1.5);
    room.jump(60.0);
    assert_eq!((room.speaker.clock().read_at(room.now).at, room.speaker.clock().serial()), (60.0, 1));
    // The decoder begins a little before, as it has to.
    room.at = 59.99;
    let before = room.heard().len() + 240;
    room.run(1.0);
    assert_eq!(room.has(&News::Ready(1)), 1);
    assert!((room.clock() - 61.0).abs() < 0.02, "{}", room.clock());
    let heard = room.heard();
    let first = moment_of(&heard[before + 400..before + 1424]);
    assert!((first - 60.0 - 400.0 / 48000.0).abs() < 0.02, "{first}");
    assert!(most_step(&heard) < 0.5, "{}", most_step(&heard));
    // Without saying where to, it is where the sound is.
    room.stop.jumps();
    room.at = 7.5;
    room.run(1.5);
    assert!((room.clock() - 7.5 - 1.25).abs() < 0.02, "{}", room.clock());
}
#[test]
fn many_jumps_in_a_row_end_at_the_last() {
    let mut room = Room::new();
    room.speaker.play();
    for to in [10.0, 300.0, 20.0, 500.0, 40.0] { room.jump(to); room.run(0.03) }
    room.run(2.0);
    assert!((room.clock() - 42.0).abs() < 0.05, "{}", room.clock());
    assert!(room.seen.iter().all(|(_, at, _)| at.is_finite()));
}
#[test]
fn a_hole_is_silent_and_what_overlaps_is_left_out() {
    let mut room = Room::new();
    room.hole = (1.024, 3.0);
    room.speaker.play();
    room.run(4.0);
    let heard = room.heard();
    assert!(heard[52000..143500].iter().all(|v| v.abs() < 1e-6), "{:?}", heard[52000..143500].iter().enumerate().find(|(_, v)| v.abs() > 1e-6));
    for i in [30000, 150000] { assert!((heard[i] - sample(i as f64 / 48000.0)).abs() < 1e-4, "{i}") }
    assert!(most_step(&heard) < 0.06, "{}", most_step(&heard));
    assert!((room.clock() - 4.0).abs() < 0.005);
    // The file says the same two seconds again.
    let mut room = Room::new();
    room.speaker.play();
    room.feed();
    room.at -= 0.2;
    room.run(3.0);
    let heard = room.heard();
    for i in [10000, 60000, 130000] { assert!((heard[i] - sample(i as f64 / 48000.0)).abs() < 1e-3, "{i}") }
    assert!(most_step(&heard) < 0.06);
}
#[test]
fn small_differences_are_no_holes() {
    // Whole milliseconds are all that the file says.
    let mut room = Room::new();
    room.speaker.play();
    let end = room.now + Duration::from_secs(4);
    let mut next = 0usize;
    while room.now < end {
        while !room.lane.is_full() {
            let exact = next as f64 * 1536.0 / 48000.0 * 1.0;
            room.at = exact;
            let mut block = room.block();
            block.at = ((exact + 0.0061 * ((next * 7 % 5) as f64 - 2.0) / 2.0) * 1000.0).round() / 1000.0;
            room.lane.give(0, block).unwrap();
            next += 1;
        }
        room.flows = false;
        room.run(0.05);
    }
    let heard = room.heard();
    // It begins with what was said of the first, and then every sample follows the last.
    let off = (0..500)
        .min_by(|a, b| {
            let d = |o: usize| (0..200).map(|i| (heard[2000 + i + o] - sample((2000 + i) as f64 / 48000.0)).abs()).sum::<f32>();
            d(*a).total_cmp(&d(*b))
        })
        .unwrap();
    for i in 2000..150000 {
        assert!((heard[i + off] - sample(i as f64 / 48000.0)).abs() < 1e-3, "{i}")
    }
}
#[test]
fn the_film_waits_for_the_net_with_its_sound() {
    let mut room = Room::new();
    let goes = Arc::new(AtomicUsize::new(0));
    let asked = goes.clone();
    // The pictures have nothing either.
    room.speaker.when_dry(move || { asked.fetch_add(1, Ordering::Relaxed); false });
    room.speaker.play();
    room.run(3.0);
    room.flows = false;
    room.run(30.0);
    let stood = room.clock();
    assert!((stood - room.at).abs() < 0.001, "{stood} {}", room.at);
    assert_eq!((room.has(&News::Dry), held(&room.played).is_running()), (1, false));
    assert!(goes.load(Ordering::Relaxed) > 0);
    room.flows = true;
    room.run(3.0);
    assert_eq!(room.has(&News::Flows), 1);
    assert!((room.clock() - stood - 3.0).abs() < 0.1, "{} {stood}", room.clock());
    let heard = room.heard();
    assert!(most_step(&heard) < 0.08, "{}", most_step(&heard));
    // Nothing of the film is missing.
    room.is_together(&heard);
}
#[test]
fn a_track_that_goes_missing_doesnt_stop_the_film() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(3.0);
    let was = room.at;
    room.flows = false;
    room.run(10.0);
    // Three quarters of a second of patience, and it goes on.
    assert!((room.clock() - was - (13.0 - was - 0.75)).abs() < 0.1, "{}", room.clock());
    // The reader knows better.
    let at = room.clock();
    room.speaker.no_sound_until(at + 100.0);
    room.run(5.0);
    assert!((room.clock() - at - 5.0).abs() < 0.02);
    // And there it is again.
    room.at = room.clock() + 1.0;
    let again = room.at;
    room.flows = true;
    room.run(3.0);
    let heard = room.heard();
    room.is_together(&heard);
    assert!(room.clock() > again);
    assert!(most_step(&heard) < 0.5);
}
#[test]
fn the_clock_goes_on_after_the_sounds_end() {
    let mut room = Room::new();
    room.end = 2.0;
    room.speaker.play();
    room.run(10.0);
    assert_eq!(room.has(&News::Ended(0)), 1);
    assert!((room.clock() - 10.0).abs() < 0.02, "{}", room.clock());
    assert!((room.heard().len() as f64 / 48000.0 - 2.0).abs() < 0.06);
    let wakes = room.wakes;
    room.run(60.0);
    assert!(room.wakes - wakes <= 65, "{}", room.wakes - wakes);
    // Back into the film.
    room.end = 1e9;
    room.jump(1.0);
    room.run(1.0);
    assert!((room.clock() - 2.0).abs() < 0.02, "{}", room.clock());
    assert!(held(&room.played).is_running());
}
#[test]
fn a_film_without_sound_has_a_clock() {
    let mut room = Room::new();
    room.speaker.set_has_sound(false);
    room.flows = false;
    room.run(1.0);
    assert_eq!((room.has(&News::Ready(0)), room.clock()), (1, 0.0));
    room.speaker.play();
    room.run(10.0);
    assert!((room.clock() - 10.0).abs() < 1e-3);
    room.speaker.set_speed(2.0, true);
    room.run(5.0);
    assert!((room.clock() - 20.0).abs() < 1e-3, "{}", room.clock());
    room.jump(100.0);
    room.run(1.0);
    assert!((room.clock() - 102.0).abs() < 1e-3, "{}", room.clock());
    assert_eq!(room.has(&News::Ready(1)), 1);
    room.speaker.pause();
    room.run(5.0);
    assert!((room.clock() - 102.0).abs() < 1e-3);
    assert_eq!(held(&room.played).opened, 0);
    // The viewer chooses a track after all.
    room.speaker.play();
    room.speaker.set_has_sound(true);
    room.speaker.set_speed(1.0, true);
    (room.at, room.flows) = (102.0, true);
    room.run(3.0);
    assert!((room.clock() - 105.0).abs() < 0.05, "{}", room.clock());
    let heard = room.heard();
    room.is_together(&heard);
}
#[test]
fn a_computer_that_slept_doesnt_skip_the_film() {
    for has_sound in [true, false] {
        let mut room = Room::new();
        room.speaker.set_has_sound(has_sound);
        room.speaker.play();
        room.run(5.0);
        // An hour in which nobody did anything, not even the device.
        room.now += Duration::from_secs(3600);
        { let mut played = held(&room.played); played.now = Some(room.now); played.is_lost = true; }
        room.run(2.0);
        assert!(room.clock() > 6.8 && room.clock() < 9.1, "{has_sound} {}", room.clock());
    }
}
#[test]
fn headphones_come_and_go_and_the_film_keeps_its_place() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(5.0);
    // Unplugged, and another device with another rate is there.
    { let mut played = held(&room.played); played.is_lost = true; played.opens.push_back(Ok((44100, two()))); }
    let heard = held(&room.played).heard.len();
    room.run(2.0);
    assert!((room.clock() - 7.0).abs() < 0.05, "{}", room.clock());
    assert_eq!(held(&room.played).opened, 2);
    let gap = held(&room.played).heard[heard..].chunks_exact(2).position(|v| v[0].abs() > 0.1).unwrap() as f64 / 44100.0;
    assert!(gap < 0.25, "{gap}");
    // The default device is another one.
    { let mut played = held(&room.played); played.has_changed = true; played.opens.clear(); }
    room.run(2.0);
    assert!((room.clock() - 9.0).abs() < 0.09, "{}", room.clock());
    let heard = room.heard();
    room.is_together(&heard);
    for two in room.seen.windows(2) { assert!(two[1].1 >= two[0].1 && two[1].1 - two[0].1 < 0.03, "{two:?}") }
}
#[test]
fn without_any_device_the_film_goes_on_and_sound_comes_when_it_can() {
    let mut room = Room::new();
    held(&room.played).opens.push_back(Err(Fault::Other("taken".into())));
    room.speaker.play();
    room.run(10.0);
    assert!((room.clock() - 10.0).abs() < 0.3, "{}", room.clock());
    let tries = held(&room.played).opened;
    assert!((5..12).contains(&tries), "{tries}");
    held(&room.played).opens.clear();
    let at = room.clock();
    room.run(4.0);
    assert!((room.clock() - at - 4.0).abs() < 0.05, "{} {at}", room.clock());
    let heard = room.heard();
    room.is_together(&heard);
    for two in room.seen.windows(2) { assert!(two[1].1 >= two[0].1 && two[1].1 - two[0].1 < 0.03, "{two:?}") }
}
#[test]
fn a_device_that_hangs_is_opened_again() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(3.0);
    held(&room.played).drift = -1.0;
    room.run(2.5);
    held(&room.played).drift = 0.0;
    room.run(5.0);
    assert!(held(&room.played).opened > 1);
    assert!((room.clock() - 10.5).abs() < 1.5, "{}", room.clock());
}
#[test]
fn other_speeds_are_heard_soon_and_the_clock_knows_when() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(2.0);
    let mut last = 1.0f64;
    for (speed, keeps) in [(1.5, true), (2.0, false), (0.5, true), (4.0, true), (1.0, true)] {
        let before = room.clock();
        room.speaker.set_speed(speed, keeps);
        room.run(4.0);
        let film = room.clock() - before;
        assert!((film - 4.0 * speed).abs() < 0.2 * (speed - last).abs() + 0.04, "{speed}: {film}");
        last = speed;
        assert_eq!(room.speaker.clock().speed(), speed);
    }
    // At normal speed again, the sound says where the film is.
    let heard = room.heard();
    room.is_together(&heard);
    for two in room.seen.windows(2) { assert!(two[1].1 >= two[0].1 - 1e-9 && two[1].1 - two[0].1 < 0.02, "{two:?}") }
}
#[test]
fn it_keeps_to_the_display() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(2.0);
    assert!(room.speaker.clock().lock_to(1.001));
    room.run(2.0);
    let (begin, clock) = (room.now, room.clock());
    room.run(20.0);
    let pace = (room.clock() - clock) / (room.now - begin).as_secs_f64();
    assert!((pace - 1.001).abs() < 1e-4, "{pace}");
    assert_eq!(room.speaker.clock().speed(), 1.0);
    assert!(most_step(&room.heard()) < 0.5);
}
#[test]
fn sound_moves_against_the_picture() {
    for delay in [0.3, -0.3] {
        let mut room = Room::new();
        room.speaker.play();
        room.run(3.0);
        room.speaker.set_delay(delay);
        room.run(3.0);
        let heard = room.heard();
        // A third of a second later than the picture means that older sound is heard.
        let sound = moment_of(&heard[heard.len() - 1024..]);
        assert!((room.clock() - 6.0).abs() < 0.01 && (sound - room.clock() + delay).abs() < 0.04, "{delay}: {sound} {}", room.clock());
        assert!(most_step(&heard) < 0.15, "{}", most_step(&heard));
    }
}
#[test]
fn volume_goes_in_the_macs_steps() {
    let mut room = Room::new();
    room.speaker.play();
    room.speaker.set_volume(0.5);
    room.run(1.0);
    let most = |room: &Room| { let heard = room.heard(); heard[heard.len() - 4800..].iter().fold(0f32, |most, v| most.max(v.abs())) };
    assert!((most(&room) - 0.5 * 0.125).abs() < 0.002, "{}", most(&room));
    room.speaker.set_muted(true);
    room.run(1.0);
    assert_eq!(most(&room), 0.0);
    room.speaker.set_muted(false);
    room.speaker.set_volume(1.0);
    room.speaker.set_look(Look { boost: 2.0, ..Look::default() });
    room.run(2.0);
    // Twice as loud, as far as there is room.
    assert!((0.85..0.9).contains(&most(&room)), "{}", most(&room));
}
#[test]
fn a_track_may_change_on_its_way() {
    let mut room = Room::new();
    room.speaker.play();
    room.run(1.0);
    room.places = [Place::Left, Place::Right, Place::Centre, Place::Low, Place::SideLeft, Place::SideRight].into();
    room.run(2.0);
    assert!((room.clock() - 3.0).abs() < 0.02);
    (room.places, room.rate) = (two(), 44100);
    room.run(2.0);
    assert!((room.clock() - 5.0).abs() < 0.02, "{}", room.clock());
    assert_eq!(held(&room.played).opened, 1);
    assert!(most_step(&room.heard()) < 0.4, "{}", most_step(&room.heard()));
    let heard = room.heard();
    room.is_together(&heard);
}
#[test]
fn nonsense_does_no_harm() {
    let mut room = Room::new();
    room.speaker.play();
    room.flows = false;
    let bad = |at: f64, rate: u32, places: &[Place], count: usize| Block { at, serial: 0, rate, places: places.into(), samples: vec![0.1; count] };
    for block in [
        bad(0.0, 48000, &two(), 9000),
        bad(f64::NAN, 48000, &two(), 960),
        bad(1e12, 48000, &two(), 960),
        bad(-5.0, 48000, &two(), 960),
        bad(0.1, 0, &two(), 960),
        bad(0.1, 48000, &[], 960),
        bad(0.1, 48000, &[Place::Left; 40], 4000),
        bad(0.1, 48000, &two(), 0),
        bad(0.2, 48000, &two(), 9000),
    ] {
        room.lane.give(0, block).unwrap()
    }
    room.run(3.0);
    assert!(room.seen.iter().all(|(_, at, _)| at.is_finite() && *at < 100.0), "{:?}", room.seen.last());
    assert!(room.heard().iter().all(|v| v.is_finite()));
}
#[test]
fn the_real_thread_plays_and_ends() {
    let stop = Stop::new();
    let (lane, output) = (Lane::of(&stop, 64), Counting::new());
    let played = output.played();
    held(&played).keeps = true;
    let (give, ready) = std::sync::mpsc::channel();
    let speaker = Speaker::new(lane.clone(), &stop, Box::new(output), move |news| _ = give.send(news));
    for i in 0..60 { lane.give(0, Block { at: i as f64 * 0.032, serial: 0, rate: 48000, places: two(), samples: vec![0.25; 3072] }).unwrap() }
    while ready.recv_timeout(Duration::from_secs(20)).unwrap() != News::Ready(0) {}
    let (clock, begin) = (speaker.clock(), Instant::now());
    speaker.play();
    std::thread::sleep(Duration::from_millis(500));
    let (at, passed) = (clock.now(), begin.elapsed().as_secs_f64());
    assert!((at - passed).abs() < 0.1, "{at} {passed}");
    speaker.pause();
    std::thread::sleep(Duration::from_millis(150));
    let at = clock.now();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(clock.now(), at);
    drop(speaker);
    std::thread::sleep(Duration::from_millis(150));
    assert!(ready.iter().count() < 9, "the thread is over, and what it tells with it");
}
