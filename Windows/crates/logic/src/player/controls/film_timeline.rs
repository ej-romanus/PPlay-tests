//! What the timeline shows, and what a finger and a pointer do on it.

use super::{PlayerLayout, TimelinePlace};
use crate::player::preview::Scrub;
use crate::player::skips::SkipPart;
use crate::player::touch::Loop;
use crate::player::{Chapter, Clock};
use pplay_base::{Setting, tr};

pub struct FilmTimeline;

/// The words at the end of the line, and the same for a screen reader.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineTold {
    /// The text never changes and has room for all of them, or the line would grow and shrink under the finger. No theme's digits are wider than its zero.
    pub room: String,
    pub text: String,
    /// Behind it and fainter, where there is room for both.
    pub whole: Option<String>,
    pub label: String,
    pub value: String,
}

/// The picture and the time at the finger, and the chapter it is in, over the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Bubble {
    pub shows_picture: bool,
    pub first: String,
    /// The first line says to let go, in smaller letters.
    pub stays: bool,
    /// Below it. Empty where there is nothing more to say.
    pub more: String,
    pub shows_hint: bool,
}

/// What of the part that repeats is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoopMark {
    End(f64),
    /// From one place to another.
    Part(f64, f64),
}

impl FilmTimeline {
    /// At the end of the line: where the film is, or else what is left of it.
    pub const SHOWS_PLACE: Setting<bool> = Setting::new("TimelineShowsLength", false);
    /// How many drags were told of the pictures further up.
    pub const HINTS: Setting<i64> = Setting::new("ScrubHints", 0);
    pub const MOST_HINTS: i64 = 3;

    /// So long a finger has to be down until it looks for a place, and didn't just tap.
    pub const LOOKS_AFTER: f64 = 0.8;
    /// The picture that was let go of stays until the film is there. Mostly that is at once, and then nothing fades either.
    pub const AT_ONCE: f64 = 0.15;
    pub const LANDS_WITHIN: f64 = 6.0;
    /// How often it looks how far the film is loaded.
    pub const LOOKS: f64 = 1.0;

    /// How high the finger is above the line, from its place in the 44 points that take it.
    pub fn lift(y: f64) -> f64 { 22.0 - y }
    /// How many pictures the strip gets on each side.
    pub fn reach(layout: &PlayerLayout) -> i64 { if layout.is_big() { 3 } else { 2 } }

    /// The line is thin, so it grows while a finger is on it.
    pub fn thick(usual: f64, is_held: bool, has_glance: bool) -> f64 { if is_held { usual + 5.0 } else if has_glance { usual + 3.0 } else { usual } }

    /// - `is_looking`: for `LOOKS_AFTER` already.
    /// - `has_pictures`: there can be some, and there is one.
    pub fn shows_hint(teaches: bool, is_looking: bool, has_pictures: bool) -> bool {
        teaches && is_looking && has_pictures && FilmTimeline::HINTS.get() < FilmTimeline::MOST_HINTS
    }
    /// The finger let go, and had been told.
    pub fn told() { FilmTimeline::HINTS.set(FilmTimeline::HINTS.peek() + 1) }
    /// Whoever found the small steps needn't be told again.
    pub fn found() { if FilmTimeline::HINTS.peek() < FilmTimeline::MOST_HINTS { FilmTimeline::HINTS.set(FilmTimeline::MOST_HINTS) } }

    pub fn clock(time: f64, duration: f64, shows_place: bool, layout: &PlayerLayout) -> TimelineTold {
        let (whole, has_both) = (Clock::text(duration), shows_place && layout.has_words());
        let zeros: String = whole.chars().map(|letter| if letter.is_ascii_digit() { '0' } else { letter }).collect();
        TimelineTold {
            room: if has_both { format!("{zeros} / {zeros}") } else { zeros },
            text: Clock::text(if shows_place { time } else { duration - time }),
            whole: has_both.then(|| format!(" / {whole}")),
            label: if shows_place { tr!("Time elapsed") } else { tr!("Time left") },
            value: if shows_place { FilmTimeline::spoken(time, duration) } else { TimelinePlace::spoken(duration - time) },
        }
    }

    /// What a screen reader says of the line itself.
    pub fn spoken(time: f64, duration: f64) -> String {
        if duration > 0.0 { tr!("%@ of %@", TimelinePlace::spoken(time), TimelinePlace::spoken(duration)) } else { TimelinePlace::spoken(time) }
    }

    /// Where the chapter under the finger begins. One feels it when that changes from one to another.
    pub fn chapter_at(scrub: Option<&Scrub>, chapters: &[Chapter]) -> Option<f64> { scrub.filter(|scrub| !scrub.is_fine()).and_then(|scrub| Some(Chapter::at(chapters, scrub.to())?.start)) }
    /// One feels it when the finger is back where it began.
    pub fn is_home(scrub: Option<&Scrub>) -> Option<bool> { scrub.filter(|scrub| !scrub.is_fine()).map(Scrub::stays) }

    /// The bubble's lower edge, from the top of the line. A pointer's is always the higher number.
    pub fn bubble_y(layout: &PlayerLayout, is_glance: bool) -> f64 { if layout.is_tall() && !is_glance { -29.0 } else { -15.0 } }
    pub fn bubble_width(layout: &PlayerLayout) -> f64 { if layout.is_big() { 268.0 } else { 208.0 } }

    /// - `is_glance`: a pointer rests there, and hasn't taken hold of the film.
    /// - `hints`: from `shows_hint`.
    pub fn bubble(scrub: &Scrub, parts: &[SkipPart], chapters: &[Chapter], is_glance: bool, has_picture: bool, hints: bool) -> Bubble {
        let to = scrub.to();
        let name = parts.iter().find(|part| to >= part.start && to < part.end).map(|part| part.kind.name())
            .or_else(|| Chapter::at(chapters, to).map(|chapter| chapter.title.clone())).unwrap_or_default();
        // A pointer hasn't taken hold of the film, so nothing is to be let go. Nor is there a way yet while the finger only rests on the knob.
        let is_home = scrub.stays() && !is_glance;
        let way = || format!("{}{}", if to < scrub.from { "−" } else { "+" }, Clock::text((to - scrub.from).abs()));
        let more = if is_home { String::new() } else if is_glance { name } else if name.is_empty() { way() } else { format!("{}, {name}", way()) };
        let stays = is_home && scrub.has_left();
        Bubble {
            shows_picture: !is_home && has_picture, first: if stays { tr!("Let go here to stay") } else { Clock::text(to) }, stays, more, shows_hint: hints && !is_home && !is_glance,
        }
    }

    /// Lines below the timeline for the opening, the recap and the credits, for whoever looks for a place: where each begins, and how wide it is.
    pub fn skip_marks(parts: &[SkipPart], duration: f64, width: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        let parts = if duration > 0.0 { parts } else { &[] };
        parts.iter().filter_map(move |part| {
            let (from, to) = (TimelinePlace::part(part.start, duration), TimelinePlace::part(part.end, duration));
            // A speck says nothing.
            (width * (to - from) >= 6.0).then_some((width * from, width * (to - from)))
        })
    }

    /// The part that repeats, or its start while the end is still missing. The panel says it in words.
    pub fn loop_marks(now: Option<Loop>, duration: f64, width: f64) -> Vec<LoopMark> {
        let at = |time: f64| width * TimelinePlace::part(time, duration);
        match now {
            _ if duration <= 0.0 => Vec::new(),
            None => Vec::new(),
            Some(Loop::From(start)) => vec![LoopMark::End(at(start))],
            Some(Loop::Between(start, end)) => vec![LoopMark::Part(at(start), at(end).max(at(start))), LoopMark::End(at(start)), LoopMark::End(at(end))],
        }
    }
}

/// The middle of a view over the finger, which never goes past the ends of the timeline.
pub fn over_finger(x: f64, view: f64, all: f64) -> f64 { if view < all { x.max(view / 2.0).min(all - view / 2.0) } else { all / 2.0 } }
