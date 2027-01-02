//! Decides when the next episode is offered, and when it starts by itself.

use std::cell::Cell;

use pplay_base::Signal;

use crate::player::skips::{SkipKind, SkipPart};
use crate::player::{PlaybackSettings, SkipChoice};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextCard {
    /// With the seconds until it starts, or `None` when that takes a touch.
    Next { seconds: Option<i64>, is_in_credits: bool },
    /// So many episodes have played without a touch.
    Asking { episodes: i64 },
    /// Nothing follows, but there are other titles like it. `stands_alone` for as long as it is there without the controls.
    Over { stands_alone: bool },
}

impl NextCard {
    /// Outside of known credits it may lie over a scene, so until the last seconds it is no more than a line.
    pub fn is_small(self) -> bool { matches!(self, NextCard::Next { seconds, is_in_credits: false } if seconds.unwrap_or(i64::MAX) > 10) }
    /// It has the corner for itself.
    pub fn is_large(self) -> bool { !matches!(self, NextCard::Over { .. }) && !self.is_small() }
}

/// What the viewer set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NextWishes {
    pub plays_next: bool,
    /// How many episodes may play without a touch. 0 for any number.
    pub limit: i64,
    pub credits: SkipChoice,
    /// How long there is to answer, in seconds.
    pub countdown: f64,
}

impl Default for NextWishes {
    fn default() -> NextWishes { NextWishes { plays_next: true, limit: 3, credits: SkipChoice::Button, countdown: UpNext::COUNTDOWN } }
}

impl NextWishes {
    /// - `needs_time`: the viewer finds a button by listening, which takes longer than a look.
    pub fn saved(needs_time: bool) -> NextWishes {
        NextWishes {
            plays_next: PlaybackSettings::plays_next(), limit: PlaybackSettings::asks_after(), credits: PlaybackSettings::choice(SkipKind::Credits),
            countdown: if needs_time { 30.0 } else { UpNext::COUNTDOWN },
        }
    }

    /// Whether to ask if anyone is still there, before the next one starts by itself.
    fn asks_first(&self, alone: i64, is_long: bool) -> bool {
        self.plays_next && self.limit > 0 && alone + 1 >= self.limit && (self.limit != PlaybackSettings::USUAL_ASKING || is_long)
    }
}

/// When it is time to offer it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closing {
    pub offer: f64,
    /// The offer is at the credits, and nothing comes after them.
    pub is_credits: bool,
    /// Sure enough of that to leave before the end. A single list that is wrong would cut off the last act.
    pub may_leave: bool,
}

impl Closing { pub fn at(offer: f64) -> Closing { Closing { offer, is_credits: false, may_leave: true } } }

/// Decides when the next episode is offered, and when it starts by itself. It only counts: what it says is done elsewhere.
/// Window's thread only.
#[derive(Default)]
pub struct UpNext {
    pub card: Signal<Option<NextCard>>,
    /// The viewer wants to see the credits.
    is_dismissed: Cell<bool>,
    last: Cell<Option<f64>>,
    /// How long the card has counted, in seconds of the clock on the wall.
    counted: Cell<f64>,
    /// Nobody had touched anything for long when it was first offered. A card that counts doesn't become a question.
    is_long: Cell<Option<bool>>,
}

/// What plays at the moment that `moved` is called for.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    pub length: f64,
    /// The sure ones among what can be skipped.
    pub parts: &'a [SkipPart],
    pub speed: f64,
    /// How many episodes began by themselves since the last touch.
    pub alone: i64,
    /// How long ago that was.
    pub untouched: f64,
    /// It plays in front of the viewer, and nobody is doing anything with it.
    pub is_watching: bool,
}

/// Without known credits it is offered this long before the end.
const USUAL: f64 = 30.0;
/// A scene after the credits is part of the episode, so then there is only a short moment.
const SHORT: f64 = 8.0;
/// How long an offer stays that may be too early.
const EARLY: f64 = 12.0;

impl UpNext {
    pub const COUNTDOWN: f64 = 10.0;
    /// Three episodes of a short series are less than one film, so it also takes this long before it asks.
    pub const LONG: f64 = 2.0 * 3600.0;

    pub fn new() -> UpNext { UpNext::default() }

    /// Returns true to start the next one now.
    pub fn moved(&self, time: f64, now: Moment, wishes: NextWishes) -> bool {
        let passed = self.last.get().map_or(0.0, |last| time - last);
        self.last.set(Some(time));
        let length = now.length;
        if length <= 0.0 { return false }
        let closing = UpNext::closing(length, now.parts, wishes.credits);
        if time < closing.offer {
            // Gone back from the credits.
            self.is_dismissed.set(false);
            self.counted.set(0.0);
            self.is_long.set(None);
            self.card.set(None);
            return false;
        }
        let is_long = self.is_long.get().unwrap_or(now.untouched >= UpNext::LONG);
        self.is_long.set(Some(is_long));
        if self.is_dismissed.get() { return false }
        let next = |seconds, is_in_credits| Some(NextCard::Next { seconds, is_in_credits });
        // The film has the screen for itself again after a moment, until its last seconds.
        if !closing.may_leave && length - time > USUAL {
            self.card.set(if time - closing.offer < EARLY { next(None, false) } else { None });
            return false;
        }
        if wishes.asks_first(now.alone, is_long) {
            self.card.set(Some(NextCard::Asking { episodes: now.alone + 1 }));
            return false;
        }
        if !wishes.plays_next {
            self.card.set(next(None, closing.is_credits && closing.may_leave));
            return false;
        }
        if !(closing.is_credits && closing.may_leave) {
            // It may be a scene, so it plays to its end.
            self.card.set(next(Some(whole((length - time) / now.speed.max(0.1))), false));
            return false;
        }
        // Not for a viewer who went into the credits to see something there.
        if now.is_watching && wishes.credits == SkipChoice::AtOnce && time - closing.offer < 5.0 { return true }
        // From when the card is there, and not for a jump.
        if now.is_watching && matches!(self.card.peek(), Some(NextCard::Next { .. })) && passed > 0.0 && passed < 3.0 {
            self.counted.set(self.counted.get() + passed / now.speed.max(0.1));
        }
        // Back from the small window, there is a moment to see what comes.
        if now.is_watching && self.counted.get() >= wishes.countdown { return true }
        self.card.set(next(Some(whole(wishes.countdown - self.counted.get())), true));
        false
    }

    /// Nothing comes after this one, and in its credits nobody misses anything by looking at what else there is. Call it in place of `moved`.
    pub fn closes(&self, time: f64, length: f64, parts: &[SkipPart]) {
        self.forget();
        let is_last = |part: &&SkipPart| part.is_sure && part.kind == SkipKind::Credits && part.start >= length * 0.75 && part.end > length - 8.0;
        let start = if length > 0.0 { parts.iter().find(is_last).map(|part| part.start) } else { None };
        self.card.set(start.filter(|start| time >= *start).map(|start| NextCard::Over { stands_alone: time - start < EARLY }));
    }

    /// The film is over.
    /// - `is_seen`: the viewer has the player in front of them. Nothing starts out of sight.
    /// - Returns true to start the next one now.
    pub fn ended(&self, alone: i64, untouched: f64, is_seen: bool, wishes: NextWishes) -> bool {
        if wishes.asks_first(alone, self.is_long.get().unwrap_or(untouched >= UpNext::LONG)) {
            self.card.set(Some(NextCard::Asking { episodes: alone + 1 }));
            return false;
        }
        if wishes.plays_next && is_seen { return true }
        self.card.set(Some(NextCard::Next { seconds: None, is_in_credits: false }));
        false
    }

    /// The next one still starts at the end.
    pub fn dismiss(&self) {
        self.is_dismissed.set(true);
        self.card.set(None);
    }

    /// For when there is no next one after all, or it is starting.
    pub fn clear(&self) {
        self.forget();
        self.card.set(None);
    }

    fn forget(&self) {
        self.is_dismissed.set(false);
        self.last.set(None);
        self.counted.set(0.0);
        self.is_long.set(None);
    }

    /// Credits that run to the end are the moment for the next episode.
    pub fn closing(length: f64, parts: &[SkipPart], credits: SkipChoice) -> Closing {
        let (usual, short) = (Closing::at(length - USUAL.min(length / 4.0)), Closing::at(length - SHORT.min(length / 4.0)));
        let late = late(parts);
        let mut closing = usual;
        for (at, first) in late.iter().enumerate() {
            if !(first.kind == SkipKind::Credits && first.start >= length / 2.0 && length - first.start <= 600.0) { continue }
            if length - end(at, &late) <= 8.0 {
                // Whoever wants to see them all is only asked in their last seconds.
                if credits == SkipChoice::Never { return short }
                return Closing { offer: first.start, is_credits: true, may_leave: first.is_agreed || length - first.start <= (length * 0.08).max(150.0) };
            }
            closing = short;
        }
        closing
    }

    /// Where the credits begin with which it is over. `None` unless that is agreed, as a film is then taken for seen.
    pub fn credits(length: f64, parts: &[SkipPart]) -> Option<f64> {
        let late = late(parts);
        late.iter().enumerate().find(|(at, first)| {
            first.kind == SkipKind::Credits && first.is_agreed && first.start >= length / 2.0 && length - first.start <= 1500.0
                && length - end(*at, &late) <= 8.0
        }).map(|(_, first)| first.start)
    }
}

fn whole(seconds: f64) -> i64 { (seconds.ceil() as i64).max(1) }

fn late(parts: &[SkipPart]) -> Vec<SkipPart> {
    let mut late: Vec<SkipPart> = parts.iter().filter(|part| part.is_sure && part.kind.is_late() && part.end > part.start).copied().collect();
    late.sort_by(|one, other| one.start.total_cmp(&other.start));
    late
}

/// A preview of the next episode often follows the credits.
fn end(at: usize, late: &[SkipPart]) -> f64 {
    late[at + 1..].iter().fold(late[at].end, |end, next| if next.start <= end + 6.0 { end.max(next.end) } else { end })
}
