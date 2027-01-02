//! How smooth a film was, for the statistics page, the log, and for whoever decides how much the graphics card can do.

use pplay_base::tr;
use pplay_reel::Seconds;

/// What became of the pictures. Ported from Engine/Apple/Shaders/SMPVEnhancedHDR.mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    /// Pictures that were handed over, and that were left out because their time was over.
    pub presented: u64, pub drops: u64,
    /// Pictures that were handed over too late for their refresh, and that came to the screen clearly after their time.
    pub behind: u64, pub late: u64,
    /// Pictures that nobody saw because the next covered them.
    pub covered: u64,
    /// That stayed for clearly longer or shorter than they should, or a little.
    pub uneven: u64, pub slight: u64,
    /// How much later than the sound they come, in seconds, over the last few.
    pub off: f64,
    last: Option<(f64, Seconds)>,
}
impl Tally {
    /// What comes next has nothing to do with what was before: a pause, a jump, another display.
    pub fn rests(&mut self) { self.last = None }
    pub(crate) fn presented(&mut self, is_late: bool) { self.presented += 1; self.behind += is_late as u64 }
    /// A picture came to the screen at `time`, `after` its moment. Half a refresh of a screen that shows 60 a second is seen by nobody.
    pub(crate) fn shown(&mut self, time: f64, place: Seconds, speed: f64, after: f64, refresh: f64) {
        // On a screen that shows 60 pictures a second, this is one of those too late. One that shows each of the film's once has fewer moments.
        if after > (refresh + 0.008).max(0.025) && after < 5.0 { self.late += 1 }
        if let Some((before, from)) = self.last {
            let (meant, stayed) = ((place - from) / speed.max(0.01), time - before);
            let off = (stayed - meant).abs();
            if meant > 0.0 && meant < 1.0 && off > 0.006 { if off > 0.012 { self.uneven += 1 } else { self.slight += 1 } }
        }
        self.last = Some((time, place));
    }
}

/// Whether a film played without a hitch, for the statistics and for the log. So nobody has to record the screen to find out.
/// Ported from App/Player/Smoothness.swift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothness {
    /// How many times it stood still by itself, and for how many seconds in all.
    pub stops: u32, pub stood: f64,
    /// Seconds of the film that were shown.
    pub shown: f64,
    stopped_at: Option<f64>, moved_at: f64, place: Option<Seconds>,
}
impl Default for Smoothness { fn default() -> Self { Smoothness { stops: 0, stood: 0.0, shown: 0.0, stopped_at: None, moved_at: f64::NEG_INFINITY, place: None } } }
impl Smoothness {
    /// The viewer went somewhere else or let it play again. That it loads for a moment then is no hitch.
    pub fn went(&mut self, now: f64) { self.ends(now); (self.moved_at, self.place) = (now, None) }

    pub fn waits(&mut self, waits: bool, now: f64) {
        if !waits { return self.ends(now) }
        if self.stopped_at.is_none() && now - self.moved_at > 5.0 { self.stopped_at = Some(now) }
    }

    pub fn plays(&mut self, place: Seconds) {
        if let Some(last) = self.place && place > last && place - last < 3.0 { self.shown += place - last }
        self.place = Some(place);
    }

    fn ends(&mut self, now: f64) {
        let Some(since) = self.stopped_at.take() else { return };
        self.stops += 1;
        self.stood += (now - since).max(0.0);
    }

    /// "2, 3.4 s in all"
    pub fn stop_words(&self) -> String {
        if self.stops == 0 { tr!("None") } else { tr!("%@, %@ s in all", self.stops, pplay_base::dates::decimals(self.stood, 1, 1)) }
    }

    /// `None` for a film that nobody has watched for a minute.
    /// - `dropped`: pictures that the player left out.
    /// - `drawn`: how many of those and of the late ones were the shaders' fault, where there are any.
    pub fn summary(&self, dropped: u64, drawn: Option<(u64, u64)>) -> Option<String> {
        if self.shown < 60.0 { return None }
        let drawn = drawn.map(|(skipped, late)| format!(", {skipped} skipped and {late} late with shaders")).unwrap_or_default();
        Some(format!("Watched {} min: stopped {} times for {:.1} s, {dropped} dropped{drawn}", (self.shown / 60.0).round(), self.stops, self.stood))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_what_the_viewer_did_not_cause() {
        let mut film = Smoothness::default();
        film.went(100.0);
        film.waits(true, 101.0);
        film.waits(false, 103.0);
        assert_eq!(film.stops, 0, "it has just begun");
        film.waits(true, 120.0);
        film.waits(true, 121.0);
        film.waits(false, 122.5);
        assert!(film.stops == 1 && film.stood == 2.5);
        // A skip ends the wait before it.
        film.waits(true, 200.0);
        film.went(201.0);
        film.waits(true, 202.0);
        film.waits(false, 204.0);
        assert!(film.stops == 2 && film.stood == 3.5);
    }

    #[test]
    fn says_how_much_was_watched() {
        let mut film = Smoothness::default();
        for step in 0..=236 { film.plays(step as f64 * 0.25) }
        assert_eq!(film.summary(0, None), None, "too short to say anything");
        film.plays(3000.0);
        assert_eq!(film.shown, 59.0, "that was a skip");
        for step in 1..=244 { film.plays(3000.0 + step as f64 * 0.25) }
        assert_eq!(film.summary(3, None).as_deref(), Some("Watched 2 min: stopped 0 times for 0.0 s, 3 dropped"));
        assert!(film.summary(0, Some((2, 1))).is_some_and(|words| words.ends_with("2 skipped and 1 late with shaders")));
    }

    #[test]
    fn pictures_that_stay_too_long_are_told_apart() {
        let mut tally = Tally::default();
        let mut time = 0.0;
        for (number, stays) in [0.040, 0.040, 0.048, 0.032, 0.060, 0.040].into_iter().enumerate() {
            tally.shown(time, number as f64 * 0.04, 1.0, 0.0, 1.0 / 60.0);
            time += stays;
        }
        assert_eq!((tally.uneven, tally.slight, tally.late), (1, 2, 0));
        tally.rests();
        tally.shown(time + 9.0, 7.0, 1.0, 0.03, 1.0 / 60.0);
        assert_eq!((tally.uneven, tally.slight, tally.late), (1, 2, 1));
    }
}
