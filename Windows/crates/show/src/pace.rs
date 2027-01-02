//! Which picture is shown at which of the display's refreshes. Only numbers: it knows no display, no sound and no graphics card, so all of it is tested with
//! made-up ones.
//!
//! The sound leads. Where the display could show every picture equally long if only the sound ran a tiny bit faster or slower, by 0.125 % at most, it does
//! (23.976 pictures a second on 24, 48, 60, 120 and 144 Hz), and the refreshes are counted. Everywhere else each picture comes at the refresh that is nearest
//! to its time. A picture is handed over half a refresh before its own: far from the one before, in which Windows would still take it, and far from its own,
//! for which it could be too late.

use std::time::Instant;

use pplay_reel::{Seconds, Serial};

use crate::seen::Tally;

/// A moment or a length in tenths of a microsecond, as Windows counts.
pub type Tick = i64;
pub const SECOND: f64 = 1e7;

/// Where [`Tick`]s begin.
#[derive(Clone, Copy, Debug)]
pub struct Epoch(pub Instant);
impl Epoch {
    pub fn tick(&self, at: Instant) -> Tick {
        match at.checked_duration_since(self.0) { Some(since) => (since.as_nanos() / 100) as Tick, None => -((self.0.duration_since(at).as_nanos() / 100) as Tick) }
    }
    pub fn now(&self) -> Tick { self.tick(Instant::now()) }
}

/// The most that the sound may be faster or slower for the display. It is 2 hundredths of a semitone, which nobody hears.
pub const LOCK: f64 = 0.00125;

// The film's clock

/// Where the film was at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// What is heard at `when`.
    pub at: Seconds,
    pub when: Instant,
    /// As the viewer chose it: 1 is normal. Without what [`Clock::lock_to`] adds.
    pub speed: f64,
    /// Whether it is heard, or will go on from there.
    pub moves: bool,
    /// The jump that it belongs to. Until that is the pictures' own, the clock says nothing about them.
    pub serial: Serial,
}

/// What the pictures go by, which is the sound wherever there is one.
pub trait Clock: Send {
    fn read(&self) -> Reading;
    /// Runs so much faster from now on, from `1 - LOCK` to `1 + LOCK`. `false`: it can't, because the sound goes to a receiver as it is.
    fn lock_to(&self, factor: f64) -> bool;
}

/// A clock without sound, for films that have none.
pub struct Watch(std::sync::Arc<std::sync::Mutex<Reading>>, std::sync::Arc<std::sync::atomic::AtomicU64>);
impl Clone for Watch { fn clone(&self) -> Self { Watch(self.0.clone(), self.1.clone()) } }
impl Default for Watch { fn default() -> Self { Watch::new() } }
impl Watch {
    pub fn new() -> Watch {
        let begins = Reading { at: 0.0, when: Instant::now(), speed: 1.0, moves: false, serial: 0 };
        Watch(std::sync::Arc::new(std::sync::Mutex::new(begins)), std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1f64.to_bits())))
    }
    fn factor(&self) -> f64 { f64::from_bits(self.1.load(std::sync::atomic::Ordering::Relaxed)) }
    fn change(&self, change: impl FnOnce(&mut Reading)) {
        let mut kept = pplay_reel::held(&self.0);
        *kept = moved_on(&kept, self.factor(), Instant::now());
        change(&mut kept);
    }
    pub fn play(&self, plays: bool) { self.change(|now| now.moves = plays) }
    pub fn set_speed(&self, speed: f64) { self.change(|now| now.speed = speed) }
    pub fn go_to(&self, at: Seconds, serial: Serial) { self.change(|now| (now.at, now.serial) = (at, serial)) }
}
fn moved_on(from: &Reading, factor: f64, when: Instant) -> Reading {
    let passed = if from.moves { when.saturating_duration_since(from.when).as_secs_f64() * from.speed * factor } else { 0.0 };
    Reading { at: from.at + passed, when, ..*from }
}
impl Clock for Watch {
    fn read(&self) -> Reading { let now = *pplay_reel::held(&self.0); moved_on(&now, self.factor(), Instant::now()) }
    fn lock_to(&self, factor: f64) -> bool {
        self.change(|_| ());
        self.1.store(factor.to_bits(), std::sync::atomic::Ordering::Relaxed);
        true
    }
}

/// The clock as a line through what it said. Sound devices tell their place in steps and a little off, which must not reach the pictures.
#[derive(Clone, Copy, Debug)]
struct Line { at: f64, when: Tick, speed: f64, chosen: f64, moves: bool }
impl Line {
    /// Further off than this it isn't noise: the sound stopped for a moment, or is another one.
    const FAR: f64 = 0.04;
    /// How long it takes to follow, in seconds.
    const FOLLOWS: f64 = 0.5;
    fn read(&mut self, at: Seconds, when: Tick, speed: f64, moves: bool, factor: f64) {
        let new = Line { at, when, speed: speed * factor, chosen: speed, moves };
        let off = at - self.at_tick(when);
        if !moves || !self.moves || when < self.when || (new.speed / self.speed - 1.0).abs() > 0.01 || off.abs() > Line::FAR { *self = new; return }
        let passed = (when - self.when) as f64 / SECOND;
        *self = Line { at: self.at_tick(when) + off * (1.0 - (-passed / Line::FOLLOWS).exp()), ..new };
    }
    fn at_tick(&self, when: Tick) -> Seconds { self.at + if self.moves { (when - self.when) as f64 / SECOND * self.speed } else { 0.0 } }
    fn tick_of(&self, at: Seconds) -> Tick { self.when + ((at - self.at) / self.speed.max(0.01) * SECOND).clamp(-1e15, 1e15) as Tick }
}

// The display

/// When the display begins its refreshes. Each has a number.
#[derive(Clone, Copy, Debug)]
pub struct Grid { anchor: Tick, number: i64, period: f64, misses: u32, fed: u32 }
impl Grid {
    pub fn new(anchor: Tick, period: f64) -> Grid { Grid { anchor, number: 0, period, misses: 0, fed: 0 } }
    pub fn at(&self, number: i64) -> Tick { self.anchor + ((number - self.number) as f64 * self.period).round() as Tick }
    pub fn place(&self, at: Tick) -> f64 { self.number as f64 + (at - self.anchor) as f64 / self.period }
    pub fn period(&self) -> f64 { self.period }
    /// A picture came to the screen at that time. Returns whether that was where a refresh was expected.
    pub fn feed(&mut self, shown: Tick) -> bool {
        let place = self.place(shown);
        let (number, off) = (place.round(), (place - place.round()) * self.period);
        // Over a second of silence even a good guess has moved too far.
        let is_old = (number - self.number as f64) * self.period > SECOND;
        let is_right = !is_old && off.abs() < self.period * 3.0 / 8.0;
        if is_right {
            // The first few count more, because where it began was only a guess.
            let share = 1.0 / (self.fed + 1).min(16) as f64;
            (self.anchor, self.number, self.misses) = (self.at(number as i64) + (off * share).round() as Tick, number as i64, 0);
            self.fed = self.fed.saturating_add(1);
        } else {
            self.misses += 1;
            if is_old || self.misses >= 8 || self.fed == 0 { (self.anchor, self.number, self.misses, self.fed) = (shown, number as i64, 0, 1) }
        }
        is_right
    }
}

/// How the display and the film go together: `counts` refreshes for every `pictures` pictures, and how much faster the sound has to be for that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lock { pub factor: f64, pub refreshes: i64, pub pictures: i64 }

/// - `picture`, `refresh`: how long both are, in the same unit.
/// - `most`: how much faster or slower the sound may be.
pub fn lock(picture: f64, refresh: f64, most: f64) -> Option<Lock> {
    if picture.is_nan() || refresh.is_nan() || picture <= 0.0 || refresh <= 0.0 { return None }
    (1..=5).find_map(|pictures| {
        let wanted = picture * pictures as f64 / refresh;
        let refreshes = wanted.round();
        let factor = wanted / refreshes;
        (refreshes >= 1.0 && (factor - 1.0).abs() <= most).then_some(Lock { factor, refreshes: refreshes as i64, pictures })
    })
}

// The film

// Ported from Engine/PlaybackPolicy.h.
/// The even beat of a film whose times are kept in whole milliseconds, as in Matroska. Each of them is up to half a millisecond off, and where the beat
/// falls right between two refreshes of the screen that is enough for one picture to stay too long and the next too short.
#[derive(Clone, Copy, Debug)]
pub struct Beat { last: f64 }
impl Default for Beat { fn default() -> Self { Beat { last: f64::NAN } } }
impl Beat {
    /// For each picture in turn: where it should be in the film. Its own time where that has nothing to do with the beat.
    pub fn of(&mut self, time: Seconds, length: Seconds) -> Seconds {
        let steps = if length > 0.0 { ((time - self.last) / length).round() } else { f64::NAN };
        let meant = self.last + steps * length;
        // The film's rate may be a little off, so the beat follows the times slowly.
        self.last = if (0.0..=24.0).contains(&steps) && (time - meant).abs() < 0.0015 { meant + (time - meant) * 0.05 } else { time };
        self.last
    }
}

/// The rates that films are made in, in pictures a second.
const USUAL: [f64; 13] = [24000.0 / 1001.0, 24.0, 25.0, 30000.0 / 1001.0, 30.0, 48000.0 / 1001.0, 48.0, 50.0, 60000.0 / 1001.0, 60.0, 100.0, 120000.0 / 1001.0, 120.0];

/// How many pictures a second a film really has. What the file says is often rounded, sometimes wrong, and sometimes missing.
#[derive(Clone, Copy, Debug)]
struct Rhythm { length: Seconds, last: f64, steady: u32, from: f64, count: f64, gaps: [f64; 12], filled: usize }
impl Rhythm {
    fn new(length: Seconds) -> Rhythm { Rhythm { length, last: f64::NAN, steady: 0, from: f64::NAN, count: 0.0, gaps: [0.0; 12], filled: 0 } }
    fn forget_place(&mut self) { (self.last, self.from, self.count, self.gaps, self.filled) = (f64::NAN, f64::NAN, 0.0, [0.0; 12], 0) }
    /// So many pictures on the beat in a row, and the film keeps to it.
    fn is_steady(&self) -> bool { self.steady >= 12 && self.length > 0.0 }

    /// The next picture. Returns how many steps of the beat it is after the one before, or `None` where it isn't on the beat.
    fn add(&mut self, at: Seconds) -> Option<i64> {
        let gap = at - self.last;
        self.last = at;
        if !gap.is_finite() || gap <= 0.0 || gap > 1.0 { self.forget_place(); self.last = at; self.from = at; return None }
        // A wrong length can still seem right now and then, as times in whole milliseconds are 41 and 42 in turn. So all of the last ones are looked at.
        self.gaps[self.filled] = gap;
        self.filled = (self.filled + 1) % self.gaps.len();
        let steps = if self.length > 0.0 { (gap / self.length).round() } else { 0.0 };
        if steps >= 1.0 && steps <= 24.0 && (gap - steps * self.length).abs() < 0.0015 {
            self.steady = self.steady.saturating_add(1);
            self.count += steps;
            // Whole milliseconds are 1 of 10,000 over ten seconds, and the rates with and without 1.001 are 10 apart.
            if self.count * self.length >= 10.0 {
                let real = (at - self.from) / self.count;
                if (real / self.length - 1.0).abs() > 3e-4 { self.length = usual(real, 3e-4) }
                (self.from, self.count) = (at, 0.0);
            }
            return Some(steps as i64)
        }
        (self.steady, self.from, self.count) = (0, at, 0.0);
        if self.gaps[self.gaps.len() - 1] > 0.0 {
            let mean = self.gaps.iter().sum::<f64>() / self.gaps.len() as f64;
            if self.gaps.iter().all(|gap| (gap - mean).abs() < 0.0015) { (self.length, self.gaps, self.filled) = (usual(mean, 0.004), [0.0; 12], 0) }
        }
        None
    }
}
fn usual(length: Seconds, within: f64) -> Seconds {
    let near = USUAL.iter().map(|rate| 1.0 / rate).min_by(|one, other| (one - length).abs().total_cmp(&(other - length).abs())).unwrap_or(length);
    if (near / length - 1.0).abs() <= within { near } else { length }
}

// Both together

/// The film counted in refreshes, while the sound keeps to the display.
#[derive(Clone, Copy, Debug)]
struct Cadence {
    lock: Lock,
    /// The refresh of the last picture, and how many parts of `lock.pictures` its place is beyond that.
    slot: i64, rest: i64,
    /// How much later the sound wants the picture than it comes, in ticks, over about a second. And for how many pictures it was far off.
    off: f64, far: u32,
    /// What the sound does against that.
    mends: f64,
}
impl Cadence {
    fn place(&self) -> f64 { self.slot as f64 + self.rest as f64 / self.lock.pictures as f64 }
    fn on(mut self, steps: i64) -> Cadence {
        let all = self.rest + steps * self.lock.refreshes;
        self.slot += all.div_euclid(self.lock.pictures);
        self.rest = all.rem_euclid(self.lock.pictures);
        self
    }
    fn factor(&self) -> f64 { (self.lock.factor * (1.0 + self.mends)).clamp(1.0 - LOCK, 1.0 + LOCK) }
}

/// More would fill the row of pictures that wait for their refresh, and then each waits for room instead of its time.
pub const MOST_EARLY: i32 = 2;

/// How many refreshes earlier pictures have to be handed over, because Windows puts the window together first.
#[derive(Clone, Copy, Debug)]
struct Lead { refreshes: i32, seen: [i32; 3], count: usize, changed: Tick, patience: f64 }
impl Lead {
    fn new() -> Lead { Lead { refreshes: 0, seen: [0; 3], count: 0, changed: Tick::MIN / 2, patience: 0.0 } }
    /// - `late`: by how many refreshes a picture was late, which had been handed over `with` so many earlier.
    fn seen(&mut self, late: i32, with: i32, now: Tick) {
        if with != self.refreshes { return }
        self.seen = [self.seen[1], self.seen[2], late];
        self.count += 1;
        let since = (now - self.changed) as f64 / SECOND;
        if self.count < 3 || since < self.patience { return }
        let all = self.seen;
        let by = if all[0] == all[1] && all[1] == all[2] { late } else if all.iter().filter(|late| **late > 0).count() >= 2 && late > 0 { 1 } else { 0 };
        let next = (self.refreshes + by).clamp(0, MOST_EARLY);
        if next == self.refreshes { return }
        // Each change is seen for a moment. Where Windows can't decide whether the film gets the display for itself, this doesn't follow for ever.
        let patience = if since < 20.0 { (self.patience * 2.0).clamp(0.5, 60.0) } else { 0.5 };
        *self = Lead { refreshes: next, count: 0, changed: now, patience, ..*self };
    }
}

/// The picture that is looked at.
#[derive(Clone, Copy, Debug)]
struct Front { at: Seconds, place: Seconds, steps: Option<i64> }

/// What to do with the next picture.
#[derive(Clone, Copy, Debug)]
pub enum Plan {
    /// The film stands still.
    Stands,
    /// Its time is over, or belongs to another one.
    Drop,
    Show(Turn),
}
/// When a picture comes. Goes back to [`Pace::presented`] once it did.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    /// When it should be handed over, and when it is on the screen then.
    pub hand_over: Tick, pub due: Tick,
    /// When the sound would like to have it.
    pub wanted: Tick,
    pub place: Seconds, pub speed: f64,
    /// It comes after its own refresh.
    pub is_late: bool,
    lead: i32, slot: i64, edge: f64, cadence: Option<Cadence>,
}

impl Turn {
    /// When to begin, so that the picture is there in time.
    /// - `took`: how long the processor and the graphics card usually need for one, in ticks.
    ///
    /// Right before it is handed over where that is enough: then one wakeup does for both, and the words on it are the newest. Otherwise as early as it takes, with
    /// a little to spare because it isn't always the same.
    pub fn begin(&self, took: Tick, period: f64) -> Tick {
        let ends = self.due - (self.lead as f64 * period) as Tick - (0.002 * SECOND).min(period / 4.0) as Tick;
        (self.hand_over - (0.002 * SECOND).min(period / 8.0) as Tick).min(ends - took - took / 4)
    }
}

/// Decides for one film on one display.
pub struct Pace {
    grid: Grid,
    line: Option<Line>,
    beat: Beat, rhythm: Rhythm,
    may_lock: bool,
    cadence: Option<Cadence>,
    /// Where between two refreshes the later one is taken. It moves away from whatever lies near it.
    edge: f64,
    last: Option<(i64, Tick, Tick)>,
    front: Option<Front>,
    lead: Lead,
    /// One bit for each of the last pictures: it came right after it was handed over, as only displays do that wait for pictures.
    soon: u32, is_variable: bool,
    pub tally: Tally,
}

impl Pace {
    /// - `now`: some refresh of the display, as far as anybody knows.
    /// - `length`: of one picture of the film, as its file says. 0 when it doesn't.
    pub fn new(now: Tick, hertz: f64, length: Seconds) -> Pace {
        Pace {
            grid: Grid::new(now, SECOND / hertz.max(1.0)), line: None, beat: Beat::default(), rhythm: Rhythm::new(length), may_lock: true, cadence: None, edge: 0.5,
            last: None, front: None, lead: Lead::new(), soon: 0, is_variable: false, tally: Tally::default(),
        }
    }

    /// Another display, or another rate on the same.
    pub fn set_display(&mut self, now: Tick, hertz: f64) {
        self.grid = Grid::new(now, SECOND / hertz.max(1.0));
        (self.cadence, self.last, self.edge, self.lead, self.soon, self.is_variable) = (None, None, 0.5, Lead::new(), 0, false);
        self.tally.rests();
    }
    /// A refresh that was watched, where nobody says when pictures came to the screen.
    pub fn refreshed(&mut self, at: Tick) { self.grid.feed(at); }
    pub fn hertz(&self) -> f64 { SECOND / self.grid.period }
    pub fn period(&self) -> f64 { self.grid.period }
    /// How long a picture of the film is, as far as it is known.
    pub fn length(&self) -> Seconds { self.rhythm.length }
    pub fn lead(&self) -> i32 { self.lead.refreshes }
    pub fn is_variable(&self) -> bool { self.is_variable }
    pub fn is_locked(&self) -> bool { self.cadence.is_some() }
    /// Whether the sound can run a little faster or slower.
    pub fn set_may_lock(&mut self, may: bool) { self.may_lock = may; if !may { self.cadence = None } }
    /// What the sound should run at.
    pub fn factor(&self) -> f64 { self.cadence.map_or(1.0, |cadence| cadence.factor()) }

    /// The film goes on somewhere else. Nothing from before counts.
    pub fn jumped(&mut self) {
        (self.line, self.front, self.cadence, self.last) = (None, None, None, None);
        self.beat = Beat::default();
        self.rhythm.forget_place();
        self.tally.rests();
    }
    /// It was paused, or goes on. How long a picture stayed meanwhile says nothing.
    pub fn rested(&mut self) { (self.cadence, self.last) = (None, None); self.tally.rests() }

    /// What the clock says. Ask it again for every picture.
    pub fn read(&mut self, at: Seconds, when: Tick, speed: f64, moves: bool) {
        let factor = self.factor();
        match &mut self.line { Some(line) => line.read(at, when, speed, moves, factor), None => self.line = Some(Line { at, when, speed: speed * factor, chosen: speed, moves }) }
    }
    /// Where the film is at a moment, as it is heard.
    pub fn film_at(&self, when: Tick) -> Option<Seconds> { self.line.map(|line| line.at_tick(when)) }
    /// When that moment of the film is heard. `None` while it stands still.
    pub fn when(&self, at: Seconds) -> Option<Tick> { self.line.filter(|line| line.moves).map(|line| line.tick_of(at)) }
    pub fn moves(&self) -> bool { self.line.is_some_and(|line| line.moves) }

    /// What to do with a picture. Asking again changes nothing, until [`Pace::presented`] or [`Pace::dropped`].
    /// - `at`: its time. `next`: that of the one after it, if it is there already.
    /// - `took`: how long it will take until it is drawn, in ticks. 0 if it is.
    pub fn plan(&mut self, now: Tick, at: Seconds, next: Option<Seconds>, took: Tick) -> Plan {
        let Some(line) = self.line.filter(|line| line.moves) else { return Plan::Stands };
        let front = match self.front {
            Some(front) if front.at == at => front,
            _ => {
                let steps = self.rhythm.add(at);
                let front = Front { at, place: self.beat.of(at, self.rhythm.length), steps };
                self.front = Some(front);
                front
            }
        };
        let wanted = line.tick_of(front.place);
        let (grid, period) = (self.grid, self.grid.period);
        let length = if self.rhythm.length > 0.0 { self.rhythm.length } else { next.map_or(1.0 / 24.0, |next| next - at) } / line.speed.max(0.01) * SECOND;
        let turn = |due: Tick, hand_over: f64, is_late| Turn {
            hand_over: hand_over as Tick, due, wanted, place: front.place, speed: line.speed, is_late, lead: self.lead.refreshes, slot: 0, edge: self.edge, cadence: None,
        };
        // Until then it has to be handed over, and drawn by the graphics card.
        let spare = (0.0015 * SECOND).min(period / 4.0);
        if self.is_variable {
            // The display waits for the picture, so it comes at its own time.
            let free = self.last.map_or(Tick::MIN, |(_, due, _)| due + period as Tick);
            let soonest = (now + took).max(free);
            if soonest > wanted + period as Tick && next.is_some_and(|next| line.tick_of(next) <= soonest) { return Plan::Drop }
            if free > wanted + (period / 2.0) as Tick && length <= period * 1.01 && next.is_some() { return Plan::Drop }
            let due = wanted.max(soonest);
            return Plan::Show(turn(due, due as f64, due > wanted + period as Tick))
        }

        // The nearest refresh, with an edge that keeps away from where the pictures are.
        let place = grid.place(wanted);
        let part = place - place.floor();
        let goes_up = part > self.edge;
        let edge = if goes_up { self.edge.min(part - 0.1).max(0.4) } else { self.edge.max(part + 0.1).min(0.6) };
        let nearest = place.floor() as i64 + goes_up as i64;

        let lock = if self.may_lock && self.rhythm.is_steady() { lock(self.rhythm.length / line.chosen * SECOND, period, LOCK) } else { None };
        let cadence = lock.map(|lock| match (self.cadence, front.steps) {
            (Some(cadence), Some(steps)) if (cadence.lock.refreshes, cadence.lock.pictures) == (lock.refreshes, lock.pictures) => {
                let mut cadence = Cadence { lock, ..cadence }.on(steps);
                let off = (place - cadence.place()) * period;
                // What the sound can't mend in time is mended with one refresh more or less, but not for a single reading.
                cadence.far = if off.abs() >= (0.02 * SECOND).max(period) { cadence.far + 1 } else { 0 };
                if cadence.far >= 3 {
                    let by = (off / period).round();
                    cadence.slot += by as i64;
                    (cadence.off, cadence.far) = (off - by * period, 0);
                }
                let passed = length * steps as f64 / SECOND;
                cadence.off += (off - cadence.off) * passed / (1.0 + passed);
                // Over ten seconds, and never at once: nobody should hear it.
                let wish = (cadence.off / SECOND / 10.0).clamp(-LOCK, LOCK);
                cadence.mends += (wish - cadence.mends).clamp(-0.000125, 0.000125);
                cadence
            }
            _ => Cadence { lock, slot: nearest, rest: 0, off: (place - nearest as f64) * period, far: 0, mends: 0.0 },
        });
        let mut slot = cadence.map_or(nearest, |cadence| cadence.slot);

        // Each refresh has room for one. If nobody knows of a next one, whoever decodes is late, and would be late with all of them.
        if let Some((last, ..)) = self.last && slot <= last {
            if length <= period * 1.01 && next.is_some() { return Plan::Drop }
            slot = last + 1;
        }
        // One that can't be there in time comes as soon as it can, unless the next one is due by then.
        let soonest = grid.place(now + took + spare as Tick).ceil() as i64 + self.lead.refreshes as i64;
        let is_late = slot < soonest;
        if is_late {
            if next.is_some_and(|next| grid.place(line.tick_of(next)).round() as i64 <= soonest) { return Plan::Drop }
            slot = soonest;
        }
        let due = grid.at(slot);
        Plan::Show(Turn { slot, edge, cadence, ..turn(due, due as f64 - period * (0.5 + self.lead.refreshes as f64), is_late) })
    }

    /// The picture is on its way to the screen.
    pub fn presented(&mut self, turn: &Turn, at: Tick) {
        (self.edge, self.cadence, self.front) = (turn.edge, turn.cadence, None);
        let slot = if self.is_variable { self.grid.place(turn.due).round() as i64 } else { turn.slot };
        self.last = Some((slot, turn.due, at));
        self.tally.presented(turn.is_late);
    }
    /// It is left out.
    pub fn dropped(&mut self) {
        // The count goes on without it.
        self.cadence = self.cadence.zip(self.front.and_then(|front| front.steps)).map(|(cadence, steps)| cadence.on(steps));
        self.front = None;
        self.tally.drops += 1;
    }
    /// One came to the screen at that time. `handed_over`: when it was given to Windows.
    pub fn seen(&mut self, turn: &Turn, handed_over: Tick, at: Tick, now: Tick) {
        let period = self.grid.period;
        self.soon = self.soon << 1 | (((at - handed_over) as f64) < period / 4.0) as u32;
        // Most of the last 32 for it, and half of them against it.
        let share = self.soon.count_ones();
        let was = self.is_variable;
        self.is_variable = if was { share >= 16 } else { share > 24 };
        if was != self.is_variable { (self.cadence, self.last) = (None, None) }
        self.grid.feed(at);
        if !self.is_variable { self.lead.seen(((at - turn.due) as f64 / period).round() as i32, turn.lead, now) }
        self.tally.shown(at as f64 / SECOND, turn.place, turn.speed, (at - turn.due) as f64 / SECOND, period / SECOND);
        self.tally.off += ((at - turn.wanted) as f64 / SECOND - self.tally.off) / 16.0;
    }
    /// How long the last picture has been on its way or on the screen.
    pub fn since_last(&self, now: Tick) -> Option<Tick> { self.last.map(|(_, _, at)| now - at) }
}

// Pictures in between the film's own, ported from Engine/PlaybackPolicy.h.

/// Whether there is time for pictures in between. What decides about leaving them out is ported; asking for the film's own in their turn isn't needed here,
/// because they come one after the other anyway.
#[derive(Clone, Copy, Debug, Default)]
pub struct Smoother { slow: u32, pub missed: f64, lost: f64, speed: f64 }
impl Smoother {
    /// Whether there is time for them, by what one usually takes: no longer than the refreshes between two of the film's pictures, and a quarter less for
    /// those that take longer. And the display has to come for each of the two, or there are more pictures than it can show.
    /// - `made`: how long one takes, `length` what lies between two of the film's, `call` one refresh, all in seconds.
    pub fn fits(made: f64, length: f64, call: f64) -> bool { length / 2.0 > call * 0.98 && made < 0.75 * (length / call + 0.05).floor() * call }
    /// Another speed, and going on after a pause, says nothing about what was before.
    pub fn plays(&mut self, now: f64) { if now != self.speed { *self = Smoother { speed: now, ..Smoother::default() } } }
    /// Whether they go, asked after each of them. Eight in a row, because the first one always takes longer.
    pub fn goes(&mut self, made: f64, length: f64, call: f64) -> bool {
        self.slow = if Smoother::fits(made, length, call) { 0 } else { self.slow + 1 };
        self.slow >= 8
    }
    /// The same, asked once a second while the film plays, by what was `missed` since: pictures of the film that were left out. No sooner than after three
    /// seconds, because a jump or something else that is busy for a moment costs a few as well.
    pub fn goes_for_good(&mut self) -> bool {
        self.lost = (self.lost + self.missed.min(3.0) - 0.5).max(0.0);
        self.missed = 0.0;
        self.lost >= 7.0
    }
}

/// Something that was too much for the device. It rests, and is tried again after a while, each time a longer one, or as soon as the film plays slower than
/// it did then: whoever holds a finger on it for double speed has all of it back afterwards.
#[derive(Clone, Copy, Debug)]
pub struct Breather { at: f64, until: f64, pause: f64, pub is_on: bool }
impl Default for Breather { fn default() -> Self { Breather { at: 1.0, until: 0.0, pause: 30.0, is_on: false } } }
impl Breather {
    pub fn stop(&mut self, time: f64, speed: f64) {
        (self.is_on, self.at) = (true, speed);
        if speed > 1.01 { self.until = f64::INFINITY; return }
        self.until = time + self.pause;
        self.pause = (self.pause * 2.0).min(960.0);
    }
    /// Whether it is over now. Paused says nothing about the speed, and slower than usual is no easier than usual.
    pub fn ends(&mut self, time: f64, speed: f64) -> bool {
        if !self.is_on || (time < self.until && !(speed > 0.0 && speed.max(1.0) < self.at - 0.01)) { return false }
        self.is_on = false;
        true
    }
}

// Picture by picture, ported from App/Player/AppleBackend.swift.

/// Where to go for so many pictures on or back: the middle of the picture that is wanted, where no rounding of its time can lead to the one beside it.
/// - `now`: where the film stands. `stepped_to`: where the last step went, if it was one.
/// - `shown`: where the picture that shows begins. After a step the place is in the middle of one already, and the picture may still be on its way.
/// - `rate`: pictures a second, 0 when nobody knows. `length`: of the film, 0 when nobody knows.
pub fn step_to(steps: i32, now: Seconds, stepped_to: Option<Seconds>, shown: Option<Seconds>, rate: f64, length: Seconds) -> Option<Seconds> {
    if steps == 0 || !now.is_finite() { return None }
    let picture = 1.0 / if rate > 0.0 { rate } else { 24.0 };
    let is_in_middle = stepped_to.is_some_and(|place| (place - now).abs() < picture / 4.0);
    let start = shown.filter(|shown| !is_in_middle && (shown - now).abs() < picture * 2.0).map(|shown| shown + picture / 2.0);
    let last = if length > 0.0 { (length - picture / 2.0).max(picture / 2.0) } else { f64::INFINITY };
    Some((start.unwrap_or(now) + steps as f64 * picture).max(picture / 2.0).min(last))
}

#[cfg(test)]
#[path = "pace_tests.rs"]
mod tests;
