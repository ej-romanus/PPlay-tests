//! Whether a film played without a hitch, for the statistics and for PlayerLog. So nobody has to record the screen to find out.

use crate::player::look::PictureLoad;
use pplay_base::{dates, tr};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothness {
    stops: i64,
    stood: f64,
    shown: f64,
    stopped_at: Option<f64>,
    moved_at: f64,
    place: Option<f64>,
}

impl Default for Smoothness { fn default() -> Smoothness { Smoothness { stops: 0, stood: 0.0, shown: 0.0, stopped_at: None, moved_at: f64::NEG_INFINITY, place: None } } }

impl Smoothness {
    /// How many times it stood still by itself, and for how many seconds in all.
    pub fn stops(&self) -> i64 { self.stops }
    pub fn stood(&self) -> f64 { self.stood }
    /// Seconds of the film that were shown.
    pub fn shown(&self) -> f64 { self.shown }

    /// The viewer went somewhere else or let it play again. That it loads for a moment then is no hitch.
    pub fn went(&mut self, now: f64) {
        self.ends(now);
        (self.moved_at, self.place) = (now, None);
    }

    pub fn waits(&mut self, waits: bool, now: f64) {
        if !waits { return self.ends(now) }
        if self.stopped_at.is_none() && now - self.moved_at > 5.0 { self.stopped_at = Some(now) }
    }

    pub fn plays(&mut self, place: f64) {
        if let Some(last) = self.place && place > last && place - last < 3.0 { self.shown += place - last }
        self.place = Some(place);
    }

    fn ends(&mut self, now: f64) {
        let Some(since) = self.stopped_at.take() else { return };
        self.stops += 1;
        self.stood += (now - since).max(0.0);
    }

    /// "2, 3.4 s in all"
    pub fn stop_words(&self) -> String { if self.stops == 0 { tr!("None") } else { tr!("%@, %@ s in all", self.stops, dates::decimals(self.stood, 1, 1)) } }

    /// `None` for a film that nobody has watched for a minute. In English, as all of the log.
    /// - `dropped`: pictures that Apple's player left out.
    /// - `load`: how the drawing over it went.
    pub fn summary(&self, dropped: i64, load: Option<&PictureLoad>) -> Option<String> {
        if self.shown < 60.0 { return None }
        let drawn = load.map_or_else(String::new, |load| format!(", {} skipped and {} late with shaders", load.skipped, load.late));
        Some(format!("Watched {} min: stopped {} times for {:.1} s, {dropped} dropped{drawn}", (self.shown / 60.0).round(), self.stops, self.stood))
    }
}
