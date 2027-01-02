//! Which rate of the display fits a film. Only numbers.

use crate::pace::LOCK;

/// How often a display can draw, as Windows says it in whole numbers. 23 means 23.976, and 59 means 59.94.
pub fn exact(hertz: u32) -> f64 { match hertz { 23 | 29 | 47 | 59 | 71 | 89 | 95 | 119 | 143 | 239 => (hertz + 1) as f64 / 1.001, _ => hertz as f64 } }

/// How far the display is from showing every picture of the film equally long, and for how many refreshes each stays.
fn fit(hertz: f64, fps: f64) -> (f64, f64) { let times = (hertz / fps).round().max(1.0); ((hertz / (times * fps) - 1.0).abs(), times) }
/// As good as exact. Real displays are a few parts in 100,000 off.
const SAME: f64 = 2e-4;

/// It shows every picture of the film equally long, if the sound goes along.
pub fn is_fine(hertz: f64, fps: f64) -> bool { fit(hertz, fps).0 <= LOCK && hertz >= fps * 0.99 }

/// The rate to change to, or `None` if the display is fine as it is or has none that is better.
/// - `rates`: what it can do in its size, as Windows says it.
/// - `now`: what it does, exactly.
/// - `can_lock`: the sound may run up to 0.125 % faster or slower for it.
/// - `saves`: on battery. Then the lowest that shows the film evenly, and otherwise only one that does.
pub fn choose(rates: &[u32], now: f64, fps: f64, can_lock: bool, saves: bool) -> Option<u32> {
    if !fps.is_finite() || !(10.0..=130.0).contains(&fps) { return None }
    let most = if can_lock { LOCK } else { SAME };
    let (off, times) = fit(now, fps);
    let is_fine = off <= most && now >= fps * 0.99;
    if is_fine && (!saves || times <= 2.0) { return None }
    // Each once, then twice, then whatever is nearest to that: at less than 48 a second, pages over the film move in steps.
    let worth = |times: f64| match times as u32 { 1 => 0.0, 2 => 1.0, times => times as f64 };
    rates.iter().copied()
        .map(|rate| (rate, fit(exact(rate), fps)))
        .filter(|(rate, (off, _))| *off <= most && exact(*rate) >= fps * 0.99 && (!is_fine || exact(*rate) < now * 0.99))
        .min_by(|(_, (one, one_times)), (_, (two, two_times))| (*one > SAME).cmp(&(*two > SAME)).then(worth(*one_times).total_cmp(&worth(*two_times))).then(one.total_cmp(two)))
        .map(|(rate, _)| rate)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILM: f64 = 24000.0 / 1001.0;

    #[test]
    fn a_television_follows_the_film() {
        let all = [23, 24, 25, 29, 30, 50, 59, 60, 100, 119, 120];
        for (fps, rate) in [(FILM, 23), (24.0, 24), (25.0, 25), (30000.0 / 1001.0, 29), (50.0, 50), (60000.0 / 1001.0, 59)] {
            // 59.94 on 60 is fine once the sound goes along.
            let now = if fps > 59.0 { 50.0 } else { 60.0 };
            let wanted = if fps == 30000.0 / 1001.0 { None } else { Some(rate) };
            assert_eq!(choose(&all, now, fps, true, false), wanted, "{fps}");
            assert_eq!(choose(&all, 50.01, 30.0, true, false), Some(30));
            assert_eq!(choose(&all, if fps == 50.0 { 60.0 } else { 65.0 }, fps, false, false), Some(rate), "{fps} without the sound's help");
        }
        // Some only have the other of the two.
        assert_eq!(choose(&[24, 60], 60.0, FILM, true, false), Some(24));
        assert_eq!(choose(&[24, 60], 60.0, FILM, false, false), None);
        assert_eq!(choose(&[60, 120], 60.0, FILM, true, false), Some(120));
        assert_eq!(choose(&[60, 48, 144], 60.0, 24.0, true, false), Some(48));
    }

    #[test]
    fn stays_where_nothing_is_gained() {
        for now in [24.0, 48.0, 120.0, 144.0, 240.0, 119.88] { assert_eq!(choose(&[23, 24, 60, 120], now, FILM, true, false), None, "{now}") }
        assert_eq!(choose(&[60, 75], 60.0, 25.0, true, false), Some(75));
        assert_eq!(choose(&[60], 60.0, 25.0, true, false), None);
        for odd in [0.0, f64::NAN, 5.0, 1000.0] { assert_eq!(choose(&[24, 60], 60.0, odd, true, false), None) }
    }

    #[test]
    fn a_battery_gets_the_lower_one() {
        assert_eq!(choose(&[60, 120, 48], 120.0, FILM, true, true), Some(48));
        assert_eq!(choose(&[60, 120], 120.0, 60.0, true, true), None);
        assert_eq!(choose(&[60, 120, 240], 240.0, 60.0, true, true), Some(60));
        assert_eq!(choose(&[60, 165], 165.0, FILM, true, true), None);
    }
}
