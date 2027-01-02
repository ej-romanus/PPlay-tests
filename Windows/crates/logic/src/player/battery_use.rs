//! How much of its battery the device used while a film played.

use pplay_base::{dates, tr};
use std::collections::BTreeMap;

/// How warm the device is, as far as it says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heat { #[default] Nominal, Fair, Serious, Critical }

/// What the device says now.
#[derive(Clone, Copy, Debug)]
pub struct BatteryNow<'a> {
    /// From 0 to 1, or less than 0 where the system doesn't say.
    pub level: f64,
    pub is_charging: bool,
    pub is_playing: bool,
    pub heat: Heat,
    /// Of the film since the last time.
    pub speed: f64,
    /// What the picture goes through now.
    pub drawn: Option<&'a str>,
}

/// The system tells the level in steps, often of five hundredths, so the time counts from one step to another. What came before the first is unknown.
#[derive(Clone, Debug, Default)]
pub struct BatteryUse {
    /// From 0 to 1, and when it came to that.
    first: Option<(f64, f64)>,
    last: Option<(f64, f64)>,
    level: Option<f64>,
    played: f64,
    seen: Option<f64>,
    hottest: Heat,
    /// How much of the film went by in that time. At double speed the screen and the player do twice the pictures.
    film: f64,
    /// How the film was drawn, and for how long.
    ways: BTreeMap<String, f64>,
}

impl BatteryUse {
    /// How long the film has played without power.
    pub fn played(&self) -> f64 { self.played }
    pub fn hottest(&self) -> Heat { self.hottest }

    /// Call now and then. While the film stands still, or gets its power from elsewhere, nothing counts.
    pub fn note(&mut self, now: BatteryNow, time: f64) {
        self.counts(now, time);
        self.seen = (now.is_playing && !now.is_charging).then_some(time);
    }

    fn counts(&mut self, now: BatteryNow, time: f64) {
        if now.is_playing { self.hottest = self.hottest.max(now.heat) }
        // Whoever plugs it in begins again.
        if now.is_charging || now.level < 0.0 || now.level > self.level.unwrap_or(1.0) { (self.first, self.last, self.level) = (None, None, None) }
        if now.is_charging || now.level < 0.0 { return }
        if let Some(seen) = self.seen {
            let passed = (time - seen).max(0.0);
            self.played += passed;
            self.film += passed * now.speed;
            let way = now.drawn.unwrap_or("nothing");
            match self.ways.get_mut(way) { Some(sum) => *sum += passed, None => { self.ways.insert(way.to_owned(), passed); } }
        }
        if self.level.is_some_and(|level| now.level < level) {
            self.first.get_or_insert((now.level, self.played));
            self.last = Some((now.level, self.played));
        }
        self.level = Some(now.level);
    }

    /// The part of a full battery that an hour of film takes. `None` until the level has gone down twice.
    pub fn an_hour(&self) -> Option<f64> {
        let (first, last) = (self.first?, self.last?);
        (last.0 < first.0 && last.1 - first.1 > 60.0).then(|| (first.0 - last.0) / (last.1 - first.1) * 3600.0)
    }

    /// For the statistics.
    pub fn words(&self) -> Option<String> { self.an_hour().map(|part| tr!("%@%% an hour, lasts %@ hours", (part * 100.0).round(), dates::decimals(1.0 / part, 0, 1))) }

    /// For the log, once the film closes. In English, as all of the log.
    pub fn summary(&self) -> Option<String> {
        if self.played < 600.0 { return None }
        let (speed, hundredths) = (self.film / self.played, |part: f64| (part * 100.0).round());
        let mut used = self.an_hour().map_or_else(|| "not known yet".to_owned(), |part| format!("{}% an hour", hundredths(part)));
        if let Some(part) = self.an_hour() && (speed - 1.0).abs() > 0.05 {
            used += &format!(" ({}% for an hour of film, at {} times its speed)", hundredths(part / speed), hundredths(speed) / 100.0);
        }
        let heat = ["cool", "warm", "hot", "too hot"][self.hottest as usize];
        let way = self.ways.iter().max_by(|one, other| one.1.total_cmp(other.1)).map_or_else(|| "drawn: nothing".to_owned(), |(name, time)| {
            let part = if *time < self.played * 0.95 { format!(" for {}% of the time", hundredths(time / self.played)) } else { String::new() };
            format!("drawn: {name}{part}")
        });
        Some(format!("Battery: {used}, after {} minutes without power, at most {heat}, {way}", (self.played / 60.0) as i64))
    }
}
