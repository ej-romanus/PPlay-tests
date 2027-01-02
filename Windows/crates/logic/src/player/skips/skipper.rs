//! Knows which part of the film can be left out now, and leaves it out by itself where the viewer wants that.

use std::cell::{Cell, RefCell};

use pplay_base::Signal;

use super::{SkipKind, SkipPart};
use crate::player::{PlaybackSettings, SkipChoice};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkipOffer {
    Skip(SkipPart),
    /// It was just skipped without being asked, or because a list said so that may be wrong.
    Back(SkipPart),
}

/// A part that was just left out.
#[derive(Clone, Copy)]
struct Jump {
    /// Where the film goes on.
    goal: f64,
    /// Where it was before, when a viewer did it.
    from: Option<f64>,
}

/// Knows which part of the film can be left out now, and leaves it out by itself where the viewer wants that. It never moves
/// the film: it says where to. Window's thread only.
pub struct Skipper {
    /// What the button does now.
    pub offer: Signal<Option<SkipOffer>>,
    /// The button is there while the controls are hidden too.
    pub stands_alone: Signal<bool>,
    /// An opening follows the recap at once, and goes with it.
    pub takes_opening: Signal<bool>,

    /// What can be skipped, which the timeline marks too.
    pub parts: Signal<Vec<SkipPart>>,
    length: Cell<f64>,
    is_series: Cell<bool>,
    choice: Box<dyn Fn(SkipKind) -> SkipChoice>,
    /// Those that were skipped by themselves. A viewer who goes back to one wants to see it.
    done: RefCell<Vec<SkipPart>>,
    /// When the button came, in the film's time.
    since: Cell<f64>,
    jump: Cell<Option<Jump>>,
    time: Cell<f64>,
}

/// A film lands a little before the place that it was sent to, rather than after it.
const LANDING: f64 = 8.0;
/// Too little is left of a part then.
const LEAST: f64 = 2.0;

impl Default for Skipper { fn default() -> Self { Skipper::new(PlaybackSettings::choice) } }

impl Skipper {
    pub const BRIEFLY: f64 = 3.0;
    pub const UNDO: f64 = 6.0;

    pub fn new(choice: impl Fn(SkipKind) -> SkipChoice + 'static) -> Skipper {
        Skipper {
            offer: Signal::default(), stands_alone: Signal::default(), takes_opening: Signal::default(), parts: Signal::default(), length: Cell::default(),
            is_series: Cell::default(), choice: Box::new(choice), done: RefCell::default(), since: Cell::default(), jump: Cell::default(),
            time: Cell::default(),
        }
    }

    pub fn knows(&self, parts: Vec<SkipPart>, length: f64, is_series: bool) {
        self.parts.set(parts);
        self.length.set(length);
        self.is_series.set(is_series);
    }

    /// Call it whenever the picture is somewhere else.
    /// - `is_watching`: it plays, and nobody is doing anything with it.
    /// - Returns where to go, for a part that is skipped at once.
    pub fn moved(&self, time: f64, is_watching: bool) -> Option<f64> {
        self.time.set(time);
        if let Some(jump) = self.jump.get() && (time < jump.goal - LANDING || time > jump.goal + Skipper::UNDO) { self.jump.set(None) }
        let jump = self.jump.get();
        // What was just left out isn't offered once more for the moment before its end.
        let is_here = |part: &SkipPart| {
            time >= part.start && time < part.end - LEAST && self.is_offered(part) && !jump.is_some_and(|jump| part.end <= jump.goal)
        };
        // This comes many times a second, and mostly there is nothing here.
        let (first, at_once) = self.parts.peek_with(|parts| {
            let first = parts.iter().find(|part| is_here(part)).copied();
            let skips = |part: &&SkipPart| is_here(part) && (self.choice)(part.kind) == SkipChoice::AtOnce && self.is_sure_to_skip(part);
            (first, if is_watching && first.is_some() { parts.iter().find(skips).copied() } else { None })
        });
        if let Some(part) = at_once {
            let next = self.opening(&part).filter(|next| self.is_sure_to_skip(next));
            let goal = next.map_or(part.end, |next| next.end);
            self.done.borrow_mut().push(part);
            self.done.borrow_mut().extend(next);
            self.jump.set(Some(Jump { goal, from: None }));
            self.set(Some(SkipOffer::Back(part)), true);
            return Some(goal);
        }
        let offer = self.offer.peek();
        if matches!(offer, Some(SkipOffer::Back(_))) && jump.is_some() { return None }
        let Some(part) = first else { self.set(None, false); return None };
        self.takes_opening.set(self.opening(&part).is_some());
        // Its times can still change a little. A viewer who goes back to its start sees the button again.
        let is_same = matches!(offer, Some(SkipOffer::Skip(last)) if last.kind == part.kind);
        self.since.set(if is_same { self.since.get().min(time) } else { time });
        let choice = (self.choice)(part.kind);
        self.set(Some(SkipOffer::Skip(part)), choice != SkipChoice::Brief || time - self.since.get() < Skipper::BRIEFLY);
        None
    }

    /// The button was used.
    /// - Returns where to go.
    pub fn take(&self) -> Option<f64> {
        match self.offer.peek()? {
            SkipOffer::Skip(part) => {
                let next = self.opening(&part);
                let goal = next.map_or(part.end, |next| next.end);
                self.jump.set(Some(Jump { goal, from: Some(self.time.get()) }));
                // Whoever presses it means it, so there is a way back only where a single list may be wrong.
                let is_agreed = part.is_agreed && next.is_none_or(|next| next.is_agreed);
                self.set(if is_agreed { None } else { Some(SkipOffer::Back(part)) }, !is_agreed);
                Some(goal)
            }
            SkipOffer::Back(part) => {
                let from = self.jump.take().and_then(|jump| jump.from);
                self.set(None, false);
                Some(from.unwrap_or(part.start))
            }
        }
    }

    /// The opening often follows a recap at once, and then one step is enough for both.
    fn opening(&self, recap: &SkipPart) -> Option<SkipPart> {
        if recap.kind != SkipKind::Recap || (self.choice)(SkipKind::Recap) != (self.choice)(SkipKind::Opening) { return None }
        self.parts.peek_with(|parts| {
            let follows = |part: &&SkipPart| part.start > recap.end - 2.0 && part.start < recap.end + 5.0 && part.end > recap.end;
            parts.iter().find(|part| part.kind == SkipKind::Opening && part.is_sure && follows(part)).copied()
        })
    }

    /// Credits that run to the end lead nowhere.
    fn is_offered(&self, part: &SkipPart) -> bool {
        let length = self.length.get();
        !(part.kind.is_late() && length > 0.0 && part.end > length - 8.0) && (self.choice)(part.kind) != SkipChoice::Never
    }

    fn is_sure_to_skip(&self, part: &SkipPart) -> bool {
        let length = self.length.get();
        // A list that is wrong must not throw the viewer out of a film.
        if !(self.is_series.get() && part.is_sure && length > 0.0) { return false }
        if !(if part.kind.is_late() { part.start > length / 2.0 } else { part.end < length / 2.0 }) { return false }
        !self.done.borrow().iter().any(|done| done.kind == part.kind && (done.start - part.start).abs() < 30.0)
    }

    /// Only what changed, because each change draws the button again.
    fn set(&self, offer: Option<SkipOffer>, alone: bool) { self.offer.set(offer); self.stands_alone.set(alone) }
}
