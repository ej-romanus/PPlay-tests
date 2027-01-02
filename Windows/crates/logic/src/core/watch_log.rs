//! What the core hears of a film while it plays.

use super::CoreCommand;
use crate::player::PlayerReport;
use std::time::Instant;

/// Turns what the player reports into what the core wants to know. The core counts everything between two `Played` as
/// watched, so a skip has to be told apart from playing. Players don't say which it was: the small window skips by itself.
#[derive(Clone, Debug)]
pub struct WatchLog {
    start: f64,
    paused: bool,
    /// The core hasn't heard yet that the film plays, or plays again.
    silent: bool,
    last: Option<Last>,
    told: f64,
    /// Where the credits begin, if that is known for certain.
    credits: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
struct Last { place: f64, length: f64, at: Instant }

/// Few films are in here at a time, and mostly nothing is to be told.
type Commands = Vec<CoreCommand>;

impl WatchLog {
    /// Seldom enough to cost nothing. The core sends the place to the account when the film pauses, and every few minutes.
    const INTERVAL: f64 = 5.0;
    const TOP_SPEED: f64 = 2.0;
    /// Players report several times a second. A longer silence is a stall, in which nothing plays.
    const LONGEST_SILENCE: f64 = 2.0;

    /// From where the core said that the viewer had stopped.
    pub fn new(start: f64, paused: bool) -> WatchLog { WatchLog { start, paused, silent: true, last: None, told: start, credits: None } }

    pub fn is_in_credits(&self) -> bool { self.last.is_some_and(|last| WatchLog::are_credits(last.place, last.length, self.credits)) }

    /// Whoever stops there has seen the film. A long one still tells something in its last tenth, and an episode can end before it.
    pub fn are_credits(place: f64, length: f64, credits: Option<f64>) -> bool {
        credits.map_or_else(|| WatchLog::is_late(place, length), |start| place >= start + 5.0)
    }

    /// The core takes a film that is closed there for finished.
    fn is_late(place: f64, length: f64) -> bool { place > length * 0.9 }

    pub fn commands(&mut self, report: &PlayerReport, now: Instant) -> Commands {
        match *report {
            PlayerReport::Moved { to, of } => self.moved(to, of, now),
            PlayerReport::Paused(paused) => self.pause(paused, now),
            PlayerReport::Ended => self.rest().into_iter().chain([CoreCommand::Ended {}]).collect(),
            PlayerReport::Failed => self.failed(),
            PlayerReport::Learned(_) => Vec::new(),
            PlayerReport::Credits(start) => { self.credits = start; Vec::new() }
        }
    }

    /// The player closed.
    pub fn close(&mut self) -> Commands { self.rest().into_iter().chain(self.corrected()).chain([CoreCommand::ClosePlayer {}]).collect() }

    /// The core only knows its last tenth. It hears of a place that makes it do what is right for these credits.
    fn corrected(&self) -> Option<CoreCommand> {
        let last = self.last.filter(|last| self.credits.is_some() && self.is_in_credits() != WatchLog::is_late(last.place, last.length))?;
        Some(CoreCommand::Skipped { position: if self.is_in_credits() { last.length - 1.0 } else { last.length * 0.895 }, length: last.length })
    }

    fn moved(&mut self, place: f64, length: f64, now: Instant) -> Commands {
        // Live channels have no length, and no place to keep.
        if !(length > 0.0 && place.is_finite()) { return Vec::new() }
        let mut commands = Vec::new();
        let before = self.last.unwrap_or_else(|| {
            // This also tells the core which episode it is, and has to come before anything that makes it save.
            commands.push(CoreCommand::Played { position: self.start, length });
            Last { place: self.start, length, at: now }
        });
        if std::mem::take(&mut self.silent) { commands.push(CoreCommand::Paused { paused: self.paused }) }
        self.last = Some(Last { place, length, at: now });
        let moved = place - before.place;
        let possible =
            if self.paused { 0.5 } else { now.saturating_duration_since(before.at).as_secs_f64().min(WatchLog::LONGEST_SILENCE) * WatchLog::TOP_SPEED + 1.5 };
        if moved < -0.5 || moved > possible {
            if self.told != before.place { commands.push(CoreCommand::Played { position: before.place, length }) }
            commands.push(CoreCommand::Skipped { position: place, length });
            self.told = place;
        } else if place - self.told >= WatchLog::INTERVAL {
            commands.push(CoreCommand::Played { position: place, length });
            self.told = place;
        }
        commands
    }

    fn pause(&mut self, paused: bool, now: Instant) -> Commands {
        if paused == self.paused { return Vec::new() }
        self.paused = paused;
        if let Some(last) = &mut self.last { last.at = now }
        if self.silent { return Vec::new() }
        let rest = if paused { self.rest() } else { None };
        rest.into_iter().chain([CoreCommand::Paused { paused }]).collect()
    }

    fn failed(&mut self) -> Commands {
        self.silent = true;
        self.rest().into_iter().chain([CoreCommand::Failed {}]).collect()
    }

    /// What was watched since the core last heard.
    fn rest(&mut self) -> Option<CoreCommand> {
        let last = self.last.filter(|last| last.place > self.told)?;
        self.told = last.place;
        Some(CoreCommand::Played { position: last.place, length: last.length })
    }
}
