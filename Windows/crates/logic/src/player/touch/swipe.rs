//! What one or two fingers do with the film once they move. Only the sums, without a view or a clock.

use pplay_draw::geom::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swipe {
    Across,
    Brightness,
    Volume,
    /// Down in the middle takes the film away.
    Away,
}

impl Swipe {
    /// `None` while that isn't clear yet. Hardly any finger goes straight up, and hardly anyone means to turn the sound up while
    /// moving across.
    /// - `part`: where the finger began, from 0 at the left edge to 1 at the right.
    /// - `leaves`: the film can be swiped away now.
    pub fn begins(x: f64, y: f64, part: f64, changes_levels: bool, leaves: bool) -> Option<Swipe> {
        if x.hypot(y) < 12.0 { return None }
        if x.abs() >= y.abs() { return Some(Swipe::Across) }
        if y.abs() <= x.abs() * 1.2 { return None }
        // Up there does nothing then. Whoever made it louder in the middle and went back down would lose the film.
        if leaves && Swipe::side(part).is_none() { return (y > 0.0).then_some(Swipe::Away) }
        changes_levels.then_some(if part < 0.5 { Swipe::Brightness } else { Swipe::Volume })
    }

    /// The outer edge belongs to the system, for its own swipes.
    pub fn is_free(place: Point, area: Rect) -> bool { area.inset(20.0, 20.0).contains(place) }

    /// All the way across is two minutes, however long the film is. The timeline is for more.
    pub fn place(start: f64, x: f64, width: f64, duration: f64) -> f64 { (start + x / width.max(300.0) * 120.0).max(0.0).min(duration) }

    /// Coming back to where it began leaves the film where it is.
    pub fn stays(x: f64) -> bool { x.abs() < 12.0 }

    /// From 0 to 1, which is as far as a thumb reaches.
    pub fn level(start: f64, y: f64) -> f64 { (start - y / 220.0).clamp(0.0, 1.0) }

    /// How many points the finger is past the end of that. Below 0 at the lower one.
    pub fn past(start: f64, y: f64) -> f64 {
        let wanted = start - y / 220.0;
        if wanted > 1.0 { (wanted - 1.0) * 220.0 } else { wanted.min(0.0) * 220.0 }
    }

    /// A bar gives way the less, the further the finger goes. In points.
    pub fn gives(past: f64) -> f64 { 8.0 * (past.abs() / 60.0).tanh() }

    // Away

    /// Letting go from here on closes the film.
    pub const FAR: f64 = 160.0;

    /// - `y`: how far down the picture is.
    /// - `speed`: how fast the finger still went that way, in points a second.
    pub fn leaves(y: f64, speed: f64) -> bool {
        // A short flick by accident isn't enough.
        y >= 60.0 && y + speed * 0.2 >= Swipe::FAR
    }

    /// From 0 to 1, for what goes along with it.
    pub fn part(y: f64) -> f64 { (y.max(0.0) / 260.0).min(1.0) }
    pub fn scale(y: f64) -> f64 { 1.0 - 0.14 * Swipe::part(y) }
    /// Under the finger, but it hardly goes up.
    pub fn follows(y: f64) -> f64 { if y < 0.0 { y / 3.0 } else { y } }

    /// What the way back starts with, so that it carries on from the finger: its speed in ways that are left a second, below 0 for further away.
    /// - `speed`: down, in points a second.
    /// - `down`: how far down the picture is.
    pub fn carries_on(speed: f64, down: f64) -> f64 { if down.abs() < 8.0 { 0.0 } else { (speed / -down).clamp(-10.0, 10.0) } }

    /// Which way two taps skip there, or `None` for the middle.
    pub fn side(part: f64) -> Option<i64> { if part < 0.34 { Some(-1) } else if part > 0.66 { Some(1) } else { None } }
}

/// The end of a bar, which one feels once on reaching it, and again only after going back a little.
#[derive(Clone, Copy, Debug)]
pub struct EndStop { is_reached: bool }

impl EndStop {
    pub fn new(level: f64) -> EndStop { EndStop { is_reached: level <= 0.0 || level >= 1.0 } }

    /// True when one feels it now.
    pub fn reaches(&mut self, level: f64) -> bool {
        if level <= 0.0 || level >= 1.0 { return !std::mem::replace(&mut self.is_reached, true) }
        if (0.05..=0.95).contains(&level) { self.is_reached = false }
        false
    }
}

/// Two fingers, and how large the picture is between them. 1 is as large as it was when they began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinch {
    /// How much larger the film is when it fills the screen than when all of it is seen.
    pub growth: f64,
    /// It filled the screen when they began.
    pub fills: bool,
    /// How large it still was, if it was on its way when they caught it.
    pub start: f64,
}

impl Pinch {
    pub fn new(growth: f64, fills: bool) -> Pinch { Pinch { growth, fills, start: 1.0 } }

    /// Otherwise the film has the screen's shape, and only gives way a little.
    fn has_room(&self) -> bool { self.growth > 1.02 }
    fn low(&self) -> f64 { if self.has_room() && self.fills { 1.0 / self.growth } else { 1.0 } }
    fn high(&self) -> f64 { if self.has_room() && !self.fills { self.growth } else { 1.0 } }

    /// Past either end the picture goes along with a third of the way, and not far.
    pub fn scale(&self, fingers: f64) -> f64 {
        let (wanted, most, low, high) = (fingers * self.start, if self.has_room() { 0.2 } else { 0.06 }, self.low(), self.high());
        if wanted > high { return high + ((wanted - high) / 3.0).min(most) }
        if wanted < low { return low - ((low - wanted) / 3.0).min(most) }
        wanted
    }

    /// Whichever end is nearer: true for filling the screen. A small tremble isn't enough where the two are close to each other.
    /// - `speed`: how much larger it would be after a second.
    pub fn ends(&self, fingers: f64, speed: f64) -> bool {
        let aim = (fingers + speed * 0.15) * self.start;
        if !self.has_room() { return if aim > 1.12 { true } else if aim < 0.88 { false } else { self.fills } }
        let middle = (self.low() + self.high()) / 2.0;
        // A wide film on an upright iPhone would grow five times, and nobody's fingers go half that far.
        aim > if self.fills { middle.clamp(0.75, 0.95) } else { middle.clamp(1.05, 1.35) }
    }

    /// Where it comes to rest.
    pub fn end(&self, fills: bool) -> f64 { if fills { self.high() } else { self.low() } }
}
