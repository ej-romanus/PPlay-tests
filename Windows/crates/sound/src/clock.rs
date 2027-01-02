//! Where the film is heard at this moment. Written a few times a second by whoever fills the device, read from any thread without waiting for anything.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use pplay_reel::{Seconds, Serial, held};

/// The most that [`Clock::lock_to`] takes, which nobody hears.
pub const LOCK: f64 = 0.00125;
/// Places where the film's speed changes that are known ahead.
pub(crate) const KNOTS: usize = 6;

/// Where the film was at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// What is heard at `when`.
    pub at: Seconds,
    pub when: Instant,
    /// As the viewer chose it: 1 is normal. Without what [`Clock::lock_to`] adds.
    pub speed: f64,
    /// Whether it goes on from there. Not while it is paused, jumps or waits for the net.
    pub moves: bool,
    /// The jump that it belongs to.
    pub serial: Serial,
}

/// From `when` on the film is at `at` and goes on so fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Knot { pub when: Instant, pub at: Seconds, pub pace: f64 }

/// Cloning it is cheap.
#[derive(Clone)]
pub struct Clock(Arc<Board>);

struct Board {
    /// Odd while somebody writes.
    turn: AtomicU32,
    knots: [[AtomicU64; 3]; KNOTS],
    count: AtomicU32,
    until: AtomicU64, speed: AtomicU64, serial: AtomicU32, moves: AtomicBool,
    writers: Mutex<()>,
    lock: AtomicU64, can_lock: AtomicBool,
}

fn base() -> Instant {
    static BASE: OnceLock<Instant> = OnceLock::new();
    *BASE.get_or_init(|| Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now))
}
fn number(when: Instant) -> f64 {
    let base = base();
    when.checked_duration_since(base).map_or_else(|| -(base - when).as_secs_f64(), |since| since.as_secs_f64())
}
fn moment(number: f64) -> Instant {
    if number < 0.0 { base().checked_sub(Duration::from_secs_f64(-number)).unwrap_or_else(base) } else { base() + Duration::from_secs_f64(number.min(1e9)) }
}

struct Seen { knots: [[f64; 3]; KNOTS], count: usize, until: f64, speed: f64, serial: Serial, moves: bool }

impl Default for Clock { fn default() -> Clock { Clock::new() } }
impl Clock {
    pub fn new() -> Clock {
        let clock = Clock(Arc::new(Board {
            turn: AtomicU32::new(0),
            knots: Default::default(),
            count: AtomicU32::new(0),
            until: AtomicU64::new(0),
            speed: AtomicU64::new(1f64.to_bits()),
            serial: AtomicU32::new(0),
            moves: AtomicBool::new(false),
            writers: Mutex::new(()),
            lock: AtomicU64::new(1f64.to_bits()),
            can_lock: AtomicBool::new(true),
        }));
        clock.hold(0.0, 1.0, 0);
        clock
    }
    /// The film's moment that is heard now.
    pub fn now(&self) -> Seconds { self.at(Instant::now()) }
    pub fn read(&self) -> Reading { self.read_at(Instant::now()) }
    pub fn is_moving(&self) -> bool { self.read().moves }
    pub fn speed(&self) -> f64 { self.seen().speed }
    pub(crate) fn serial(&self) -> Serial { self.seen().serial }
    /// What is heard at that moment, which may be a little ahead.
    pub fn at(&self, when: Instant) -> Seconds { self.read_at(when).at }
    pub fn read_at(&self, when: Instant) -> Reading {
        let seen = self.seen();
        let asked = number(when);
        let now = if seen.moves { asked.min(seen.until) } else { asked };
        let knot = seen.knots[..seen.count].iter().rev().find(|knot| knot[0] <= now).unwrap_or(&seen.knots[0]);
        Reading {
            at: if seen.moves { knot[1] + (now - knot[0]).max(0.0) * knot[2] } else { knot[1] },
            when,
            speed: seen.speed,
            moves: seen.moves && asked <= seen.until,
            serial: seen.serial,
        }
    }
    /// When that moment of the film will be heard, or was. `None` while the film stands still.
    pub fn when(&self, at: Seconds) -> Option<Instant> {
        let seen = self.seen();
        if !seen.moves { return None }
        let knot = seen.knots[..seen.count].iter().rev().find(|knot| knot[1] <= at).unwrap_or(&seen.knots[0]);
        if knot[2] <= 0.0 { return None }
        Some(moment(knot[0] + (at - knot[1]) / knot[2]))
    }
    /// Runs so much faster from now on, from `1 - LOCK` to `1 + LOCK`, so that the display can show every picture equally long. It glides there and is heard by
    /// nobody. `false`: it can't, because the sound goes to a receiver as it is.
    pub fn lock_to(&self, factor: f64) -> bool {
        let can = self.0.can_lock.load(Ordering::Relaxed);
        let factor = if factor.is_finite() { factor.clamp(1.0 - LOCK, 1.0 + LOCK) } else { 1.0 };
        self.0.lock.store(factor.to_bits(), Ordering::Relaxed);
        can || factor == 1.0
    }
    pub(crate) fn locked(&self) -> f64 { f64::from_bits(self.0.lock.load(Ordering::Relaxed)) }
    pub(crate) fn set_can_lock(&self, can: bool) { self.0.can_lock.store(can, Ordering::Relaxed) }

    // The same number before and after means that nobody wrote in between.
    fn seen(&self) -> Seen {
        let board = &*self.0;
        loop {
            let turn = board.turn.load(Ordering::Acquire);
            if turn & 1 == 0 {
                let real = |from: &AtomicU64| f64::from_bits(from.load(Ordering::Relaxed));
                let seen = Seen {
                    knots: std::array::from_fn(|k| std::array::from_fn(|i| real(&board.knots[k][i]))),
                    count: (board.count.load(Ordering::Relaxed) as usize).clamp(1, KNOTS),
                    until: real(&board.until),
                    speed: real(&board.speed),
                    serial: board.serial.load(Ordering::Relaxed),
                    moves: board.moves.load(Ordering::Relaxed),
                };
                fence(Ordering::Acquire);
                if board.turn.load(Ordering::Relaxed) == turn { return seen }
            }
            std::hint::spin_loop();
        }
    }
    fn write(&self, knots: &[Knot], until: f64, speed: f64, serial: Serial, moves: bool) {
        let board = &*self.0;
        let _alone = held(&board.writers);
        // What is older than the last jump doesn't count any more, whoever says it.
        if (serial.wrapping_sub(board.serial.load(Ordering::Relaxed)) as i32) < 0 { return }
        let turn = board.turn.load(Ordering::Relaxed);
        board.turn.store(turn.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        let count = knots.len().min(KNOTS);
        for (to, knot) in board.knots.iter().zip(knots) {
            for (to, v) in to.iter().zip([number(knot.when), knot.at, knot.pace]) {
                to.store(v.to_bits(), Ordering::Relaxed)
            }
        }
        board.count.store(count as u32, Ordering::Relaxed);
        board.until.store(until.to_bits(), Ordering::Relaxed);
        board.speed.store(speed.to_bits(), Ordering::Relaxed);
        board.serial.store(serial, Ordering::Relaxed);
        board.moves.store(moves, Ordering::Relaxed);
        board.turn.store(turn.wrapping_add(2), Ordering::Release);
    }
    /// It stands still there.
    pub(crate) fn hold(&self, at: Seconds, speed: f64, serial: Serial) { self.write(&[Knot { when: base(), at, pace: 0.0 }], 0.0, speed, serial, false) }
    /// It goes on, until it is told anew or that moment comes, whatever is first.
    pub(crate) fn go(&self, knots: &[Knot], until: Instant, speed: f64, serial: Serial) {
        if !knots.is_empty() {
            self.write(knots, number(until), speed, serial, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_through_its_knots_and_stops_at_the_end() {
        let (clock, now) = (Clock::new(), Instant::now());
        let after = |ms: u64| now + Duration::from_millis(ms);
        assert_eq!((clock.now(), clock.is_moving(), clock.when(3.0)), (0.0, false, None));
        clock.go(&[Knot { when: now, at: 10.0, pace: 1.0 }, Knot { when: after(100), at: 10.1, pace: 2.0 }], after(200), 2.0, 1);
        for (ms, at) in [(0, 10.0), (50, 10.05), (100, 10.1), (150, 10.2), (200, 10.3), (5000, 10.3)] {
            assert!((clock.at(after(ms)) - at).abs() < 1e-6, "{ms}")
        }
        assert!(clock.read_at(after(150)).moves && !clock.read_at(after(300)).moves);
        assert!((clock.when(10.2).unwrap() - now).as_secs_f64() - 0.15 < 1e-6);
        // What is older doesn't count, and a jump is known at once.
        clock.hold(50.0, 2.0, 2);
        clock.go(&[Knot { when: now, at: 10.0, pace: 1.0 }], after(9000), 1.0, 1);
        assert_eq!((clock.now(), clock.read().serial, clock.speed()), (50.0, 2, 2.0));
    }
    #[test]
    fn it_takes_what_nobody_hears_and_no_more() {
        let clock = Clock::new();
        assert!(clock.lock_to(1.001));
        assert_eq!(clock.locked(), 1.001);
        clock.lock_to(1.01);
        assert_eq!(clock.locked(), 1.0 + LOCK);
        clock.set_can_lock(false);
        assert!(!clock.lock_to(1.001) && clock.lock_to(1.0));
    }
    #[test]
    fn nobody_reads_half_of_it() {
        let clock = Clock::new();
        let (writer, now) = (clock.clone(), Instant::now());
        let other = std::thread::spawn(move || for i in 0..200_000u32 {
            let at = i as f64;
            writer.go(&[Knot { when: now, at, pace: 0.0 }, Knot { when: now, at, pace: 0.0 }], now + Duration::from_secs(99), at, i);
        });
        while !other.is_finished() {
            let read = clock.read_at(now);
            assert!(read.at == read.speed || !read.moves, "{read:?}");
            assert!(!read.moves || read.at == read.serial as f64)
        }
        other.join().unwrap();
    }
}
