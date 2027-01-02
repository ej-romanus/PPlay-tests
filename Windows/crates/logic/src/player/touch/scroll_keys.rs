//! A mouse's wheel over the film. Up and down is the volume, across skips. Only the sums, without a view. Two fingers on a
//! trackpad are a swipe instead.

use super::FilmKey;

#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollKeys { x: f64, y: f64 }

/// How far a wheel without notches turns for one step.
const UP: f64 = 18.0;
const ACROSS: f64 = 90.0;

impl ScrollKeys {
    /// Which key, and how often.
    /// - `x`: to the right is more, and `y` up, whichever way the computer scrolls.
    /// - `is_fine`: from a wheel without notches.
    pub fn keys(&mut self, x: f64, y: f64, is_fine: bool) -> Option<(FilmKey, usize)> {
        // One that spins fast doesn't jump all the way.
        if !is_fine { return (x != 0.0 || y != 0.0).then(|| (key(x, y), x.abs().max(y.abs()).round().clamp(1.0, 3.0) as usize)) }
        self.x += x;
        self.y += y;
        if self.x.abs() < ACROSS && self.y.abs() < UP { return None }
        let key = key(self.x / ACROSS, self.y / UP);
        *self = ScrollKeys::default();
        Some((key, 1))
    }
}

fn key(x: f64, y: f64) -> FilmKey {
    if x.abs() > y.abs() { if x > 0.0 { FilmKey::Forward } else { FilmKey::Back } } else if y > 0.0 { FilmKey::Louder } else { FilmKey::Quieter }
}
