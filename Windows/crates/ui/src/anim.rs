//! How a value goes from one to another, with SwiftUI's own curves and springs.

use std::f64::consts::PI;
use std::time::{Duration, Instant};

use smallvec::SmallVec;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    /// Over so many seconds, with a curve as in CSS.
    Bezier { x1: f64, y1: f64, x2: f64, y2: f64, time: f64 },
    /// `duration` is how long it seems to take. `bounce` goes from -1 to 1, 0 being no bounce.
    Spring { duration: f64, bounce: f64 },
}

/// Swift's `Animation`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animation { curve: Curve, delay: f64, speed: f64, repeats: Option<u32>, returns: bool }

impl Animation {
    const fn new(curve: Curve) -> Animation { Animation { curve, delay: 0.0, speed: 1.0, repeats: Some(1), returns: false } }
    pub const fn timing(x1: f64, y1: f64, x2: f64, y2: f64, time: f64) -> Animation { Animation::new(Curve::Bezier { x1, y1, x2, y2, time }) }
    pub const fn linear(time: f64) -> Animation { Animation::timing(0.0, 0.0, 1.0, 1.0, time) }
    pub const fn ease_in(time: f64) -> Animation { Animation::timing(0.42, 0.0, 1.0, 1.0, time) }
    pub const fn ease_out(time: f64) -> Animation { Animation::timing(0.0, 0.0, 0.58, 1.0, time) }
    pub const fn ease_in_out(time: f64) -> Animation { Animation::timing(0.42, 0.0, 0.58, 1.0, time) }
    /// Swift's `.spring(duration:bounce:)`.
    pub const fn spring(duration: f64, bounce: f64) -> Animation { Animation::new(Curve::Spring { duration, bounce }) }
    /// What `withAnimation { }` takes without saying anything.
    pub const USUAL: Animation = Animation::spring(0.55, 0.0);
    pub const fn delay(self, seconds: f64) -> Animation { Animation { delay: self.delay + seconds, ..self } }
    pub const fn speed(self, times: f64) -> Animation { Animation { speed: self.speed * times, ..self } }
    pub const fn repeat_forever(self, returns: bool) -> Animation { Animation { repeats: None, returns, ..self } }
    pub const fn repeat_count(self, count: u32, returns: bool) -> Animation { Animation { repeats: Some(count), returns, ..self } }

    /// Seconds from its start to its end, without the delay. A spring ends where nobody sees it move any more.
    pub fn time(&self) -> f64 {
        match self.curve {
            Curve::Bezier { time, .. } => time,
            Curve::Spring { duration, bounce } => {
                let pace = 2.0 * PI / duration.max(0.001);
                // The slowest part of it, down to a thousandth of the way.
                let damping = damping(bounce);
                let slowest = if damping > 1.0 { pace * (damping - (damping * damping - 1.0).sqrt()) } else { pace * damping.max(0.02) };
                (if damping == 1.0 { 9.3 } else { 7.0 }) / slowest
            }
        }
    }

    /// Seconds until everything is at rest. `None` for one that never ends.
    pub fn total(&self) -> Option<f64> { self.repeats.map(|count| self.delay + self.time() * count as f64 / self.speed) }

    /// How much of the way is gone after so many seconds. It can go past 1, or before 0.
    /// - `velocity`: of the value at the start, in ways per second.
    fn part(&self, seconds: f64, velocity: f64) -> (f64, bool) {
        let seconds = (seconds - self.delay) * self.speed;
        if seconds <= 0.0 { return (0.0, false) }
        let time = self.time();
        let round = (seconds / time.max(1e-6)).floor();
        if let Some(count) = self.repeats && round >= count as f64 {
            return (if self.returns && count % 2 == 0 { 0.0 } else { 1.0 }, true);
        }
        let (within, goes_back) = (seconds - round * time, self.returns && round % 2.0 == 1.0);
        let part = match self.curve {
            Curve::Bezier { x1, y1, x2, y2, time } => bezier(x1, y1, x2, y2, (within / time.max(1e-6)).clamp(0.0, 1.0)),
            Curve::Spring { duration, bounce } => spring(duration, bounce, within, if round == 0.0 { velocity / self.speed } else { 0.0 }),
        };
        (if goes_back { 1.0 - part } else { part }, false)
    }
}

fn damping(bounce: f64) -> f64 { if bounce >= 0.0 { 1.0 - bounce.min(1.0) } else { 1.0 / (1.0 + bounce.max(-0.999)) } }

fn spring(duration: f64, bounce: f64, time: f64, velocity: f64) -> f64 {
    let (pace, damping) = (2.0 * PI / duration.max(0.001), damping(bounce));
    // How far it still is from the end, which is at 1, and how fast that changes.
    let (left, speed) = (-1.0, velocity);
    let now = if (damping - 1.0).abs() < 1e-6 {
        (left + (speed + pace * left) * time) * (-pace * time).exp()
    } else if damping < 1.0 {
        let swing = pace * (1.0 - damping * damping).sqrt();
        (-damping * pace * time).exp() * (left * (swing * time).cos() + (speed + damping * pace * left) / swing * (swing * time).sin())
    } else {
        let root = (damping * damping - 1.0).sqrt();
        let (slow, fast) = (-pace * (damping - root), -pace * (damping + root));
        let first = (speed - fast * left) / (slow - fast);
        first * (slow * time).exp() + (left - first) * (fast * time).exp()
    };
    1.0 + now
}

fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    if x1 == y1 && x2 == y2 { return x }
    let at = |one: f64, two: f64, t: f64| { let u = 1.0 - t; 3.0 * u * u * t * one + 3.0 * u * t * t * two + t * t * t };
    let slope = |one: f64, two: f64, t: f64| { let u = 1.0 - t; 3.0 * u * u * one + 6.0 * u * t * (two - one) + 3.0 * t * t * (1.0 - two) };
    let mut t = x;
    for _ in 0..8 {
        let (off, slope) = (at(x1, x2, t) - x, slope(x1, x2, t));
        if off.abs() < 1e-7 { return at(y1, y2, t) }
        if slope.abs() < 1e-6 { break }
        t -= off / slope;
    }
    if (0.0..=1.0).contains(&t) && (at(x1, x2, t) - x).abs() < 1e-5 { return at(y1, y2, t) }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 { t = (low + high) / 2.0; if at(x1, x2, t) < x { low = t } else { high = t } }
    at(y1, y2, t)
}

/// A few numbers that move together, such as a place or a colour.
pub type Values = SmallVec<[f64; 4]>;

/// Numbers on their way.
#[derive(Clone, Debug)]
pub struct Way { from: Values, to: Values, velocity: Values, start: Instant, animation: Animation }

impl Way {
    /// - `before`: what moved them until now. They carry on with its speed.
    pub fn new(from: &[f64], to: &[f64], animation: Animation, now: Instant, before: Option<&Way>) -> Way {
        let velocity = match (before, animation.curve) {
            (Some(before), Curve::Spring { .. }) if before.to.len() == to.len() => {
                let (one, two) = (before.at(now), before.at(now + Duration::from_micros(500)));
                one.0.iter().zip(&two.0).map(|(one, two)| (two - one) * 2000.0).collect()
            }
            _ => std::iter::repeat_n(0.0, to.len()).collect(),
        };
        Way { from: from.into(), to: to.into(), velocity, start: now, animation }
    }

    /// The same with a speed that something else had, such as a finger: in units per second.
    pub fn with_velocity(mut self, velocity: &[f64]) -> Way { self.velocity = velocity.into(); self }

    /// Where they are, and whether they are there for good.
    pub fn at(&self, now: Instant) -> (Values, bool) {
        let seconds = now.saturating_duration_since(self.start).as_secs_f64();
        let (usual, is_over) = self.animation.part(seconds, 0.0);
        if is_over && usual == 1.0 { return (self.to.clone(), true) }
        let values = self.from.iter().zip(&self.to).zip(&self.velocity).map(|((from, to), velocity)| {
            let whole = to - from;
            let part = if *velocity == 0.0 { usual } else if whole.abs() < 1e-9 {
                // It is there, but moves: a way of 1 that ends where it starts.
                return to + self.animation.part(seconds, *velocity).0 - self.animation.part(seconds, 0.0).0;
            } else { self.animation.part(seconds, velocity / whole).0 };
            from + whole * part
        }).collect();
        (values, is_over)
    }

    /// The whole way somewhere else, by this much. What moves keeps moving as it did.
    pub fn shift(&mut self, by: &[f64]) {
        for (at, by) in self.from.iter_mut().zip(by) { *at += by }
        for (at, by) in self.to.iter_mut().zip(by) { *at += by }
    }

    pub fn end(&self) -> &[f64] { &self.to }
    pub fn animation(&self) -> Animation { self.animation }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_begin_and_end() {
        for curve in [Animation::ease_in(0.3), Animation::ease_out(0.3), Animation::ease_in_out(0.3), Animation::linear(0.3), Animation::timing(0.22, 0.9, 0.3, 1.0, 0.3),
                      Animation::spring(0.3, 0.0), Animation::spring(0.3, 0.5), Animation::spring(0.3, -0.4)] {
            assert_eq!(curve.part(0.0, 0.0).0, 0.0);
            assert!((curve.part(curve.time() * 0.9999, 0.0).0 - 1.0).abs() < 0.002, "{curve:?} {}", curve.part(curve.time() * 0.9999, 0.0).0);
            assert!(curve.part(curve.time() + 0.001, 0.0).1);
        }
        assert!((Animation::ease_in_out(1.0).part(0.5, 0.0).0 - 0.5).abs() < 1e-6);
        // Half of the way comes before half of the time.
        assert!(Animation::ease_out(1.0).part(0.3, 0.0).0 > 0.4);
    }

    #[test]
    fn a_spring_bounces_as_far_as_it_should() {
        let spring = Animation::spring(0.5, 0.5);
        let most = (0..1000).map(|step| spring.part(step as f64 / 1000.0, 0.0).0).fold(0.0, f64::max);
        // exp(-pi * 0.5 / sqrt(0.75))
        assert!((most - 1.163).abs() < 0.002, "{most}");
        assert!((0..1000).all(|step| Animation::spring(0.5, 0.0).part(step as f64 / 1000.0, 0.0).0 <= 1.0));
    }

    #[test]
    fn a_new_way_keeps_the_speed() {
        let start = Instant::now();
        let first = Way::new(&[0.0], &[100.0], Animation::spring(0.5, 0.0), start, None);
        let turn = start + Duration::from_millis(100);
        let at = first.at(turn).0;
        let second = Way::new(&at, &[0.0], Animation::spring(0.5, 0.0), turn, Some(&first));
        // It goes on for a moment before it turns around.
        assert!(second.at(turn + Duration::from_millis(5)).0[0] > at[0]);
        assert_eq!(second.at(turn + Duration::from_secs(5)), (Values::from_slice(&[0.0]), true));
    }

    #[test]
    fn one_that_returns() {
        let breath = Animation::ease_in_out(1.0).repeat_forever(true);
        assert!(breath.part(0.999, 0.0).0 > 0.99);
        assert!(breath.part(1.999, 0.0).0 < 0.01);
        assert!(!breath.part(1000.0, 0.0).1);
    }
}
