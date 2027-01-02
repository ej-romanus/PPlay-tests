//! Which set of work on the pictures the graphics card has time for. The rules are those of `Engine/PlaybackPolicy.h`, as `film/policy.rs` has them.

#[derive(Clone, Copy, Debug, Default)]
pub struct Ease { pressure: i32, stable: i32, cooldown: i32, /// Of the newest pictures with this set: how many took too long, one after the other.
    slow: u32, seen: u32 }
impl Ease {
    /// More than this for three looks in a row is too much.
    pub const MOST: f64 = 0.93;
    /// Once a second. `usage` is how much of a picture's time the card needs.
    pub fn choose(&mut self, level: i32, ceiling: i32, usage: f64, drops: i32, is_hot: bool) -> i32 {
        if self.cooldown > 0 && !is_hot { self.cooldown -= 1; return level }
        self.pressure = if usage > Ease::MOST || drops >= 2 || is_hot { self.pressure + 1 } else { 0 };
        self.stable = if !is_hot && usage > 0.0 && usage < 0.46 && drops == 0 { self.stable + 1 } else { 0 };
        if self.pressure >= 3 || is_hot && self.pressure >= 2 {
            (self.pressure, self.stable, self.cooldown) = (0, 0, 8);
            return (level - 1).max(0);
        }
        if self.stable >= 30 {
            (self.pressure, self.stable, self.cooldown) = (0, 0, 12);
            return (level + 1).min(ceiling);
        }
        level
    }
    /// For each picture with a set that is new: whether it is so much too slow that nobody should have to look at that for three seconds.
    pub fn is_hopeless(&mut self, usage: f64) -> bool {
        self.seen += 1;
        // The first ones wait for the card's driver.
        self.slow = if usage > 1.2 && self.seen > 2 { self.slow + 1 } else { 0 };
        self.seen < 48 && self.slow >= 4
    }
    pub fn is_new(&mut self) { (self.slow, self.seen, self.pressure, self.stable) = (0, 0, 0, 0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lighter_when_it_is_too_much_and_heavier_after_a_while() {
        let mut ease = Ease::default();
        assert_eq!([0.95, 0.95, 0.95].map(|usage| ease.choose(2, 3, usage, 0, false)), [2, 2, 1]);
        for _ in 0..8 { assert_eq!(ease.choose(1, 3, 2.0, 0, false), 1) }
        let all: Vec<i32> = (0..30).map(|_| ease.choose(1, 3, 0.3, 0, false)).collect();
        assert!(all[..29].iter().all(|level| *level == 1) && all[29] == 2);
        let mut ease = Ease::default();
        assert_eq!([ease.choose(1, 3, 0.1, 0, true), ease.choose(1, 3, 0.1, 0, true)], [1, 0]);
        let mut ease = Ease::default();
        assert_eq!((0..7).map(|_| ease.is_hopeless(2.0)).collect::<Vec<_>>(), [false, false, false, false, false, true, true]);
    }
}
