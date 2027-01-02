//! A finger on the timeline, and where that is in the film.

use crate::player::controls::TimelinePlace;

#[derive(Clone, Copy, Debug)]
pub struct Scrub {
    /// Where the film was when the finger came down.
    pub from: f64,
    pub duration: f64,
    /// How many pictures the strip has on each side of the one in the middle.
    pub reach: i64,
    to: f64,
    /// Well above the timeline it goes picture by picture, from this place on.
    fine: Option<(f64, f64)>,
    /// How far the finger came down beside the knob, or `None` before that is known. Someone who takes hold of the knob doesn't
    /// want the film to jump to the middle of their finger.
    beside: Option<f64>,
    /// The finger is as good as where it came down, so the film stays there.
    is_home: bool,
    /// It has been somewhere else since.
    has_left: bool,
    /// So many seconds lie between two pictures, without the strip.
    gap: f64,
}

impl Scrub {
    /// So far above the timeline the strip comes, and goes again a little lower.
    pub const UP: f64 = 60.0;
    pub const DOWN: f64 = 40.0;
    /// How far the finger moves for the next picture.
    pub const GRIP: f64 = 40.0;
    /// This close to the knob, the finger has it.
    pub const HOLD: f64 = 26.0;

    pub fn new(from: f64, duration: f64, reach: i64) -> Scrub {
        Scrub { from, duration, reach, to: from, fine: None, beside: None, is_home: true, has_left: false, gap: if duration < 20.0 * 60.0 { 5.0 } else { 10.0 } }
    }

    /// A finger that swipes across the film goes there. All the way is only two minutes, so its pictures are closer together.
    pub fn sweep(to: f64, duration: f64) -> Scrub { Scrub { gap: 5.0, ..Scrub::new(to, duration, 2) } }

    /// A pointer that only points there.
    pub fn at(x: f64, width: f64, duration: f64) -> Scrub { Scrub::new(TimelinePlace::time(x, width, duration), duration, 2) }

    pub fn to(&self) -> f64 { self.to }
    pub fn has_left(&self) -> bool { self.has_left }

    /// Within so many points of where it came down, letting go leaves the film alone. On a short line that would soon be minutes.
    pub fn home(width: f64) -> f64 { (width / 100.0).min(5.0) }

    pub fn is_fine(&self) -> bool { self.fine.is_some() }
    /// Between two pictures of the strip.
    pub fn step(&self) -> f64 { if self.duration < 20.0 * 60.0 { 5.0 } else { 15.0 } }

    /// - `x`: from the start of the timeline.
    /// - `lift`: how far the finger is above it.
    pub fn moves(&mut self, x: f64, lift: f64, width: f64) {
        let knob = TimelinePlace::part(self.from, self.duration) * width;
        let x = x + *self.beside.get_or_insert(if (knob - x).abs() <= Scrub::HOLD { knob - x } else { 0.0 });
        if let Some((start, time)) = self.fine {
            if lift > Scrub::DOWN {
                let time = time + ((x - start) / Scrub::GRIP).round() * self.step();
                if (0.0..=self.duration).contains(&time) { self.to = time }
                return;
            }
            self.fine = None;
        } else if lift > Scrub::UP {
            self.fine = Some((x, self.to));
            self.has_left = true;
            return;
        }
        self.is_home = (x - knob).abs() < Scrub::home(width);
        self.to = if self.is_home { self.from } else { TimelinePlace::time(x, width, self.duration) };
        if !self.is_home { self.has_left = true }
    }

    /// Letting go leaves the film where it was.
    pub fn stays(&self) -> bool { if self.is_fine() { (self.to - self.from).abs() < self.step() / 2.0 } else { self.is_home } }

    /// The places that pictures are wanted of, the most urgent first. Without the strip they are some seconds apart, so that a
    /// small move finds the same picture.
    pub fn places(&self) -> Vec<i64> {
        if !self.is_fine() { return vec![((self.to / self.gap).round() * self.gap).min(self.duration - 1.0).max(0.0) as i64] }
        let all = std::iter::once(0).chain((1..=self.reach.max(1)).flat_map(|by| [by, -by]));
        all.map(|by| (self.to + by as f64 * self.step()).round() as i64).filter(|place| *place >= 0 && (*place as f64) < self.duration).collect()
    }
}

impl PartialEq for Scrub {
    fn eq(&self, other: &Scrub) -> bool {
        self.from == other.from && self.to == other.to && self.is_fine() == other.is_fine() && self.duration == other.duration && self.reach == other.reach
            && self.is_home == other.is_home && self.has_left == other.has_left && self.gap == other.gap
    }
}
