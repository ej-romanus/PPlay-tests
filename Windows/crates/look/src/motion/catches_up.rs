//! What changed while a film lay over the page is seen once it is gone.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use pplay_base::{clock, exec};
use pplay_logic::look::Tone;
use pplay_ui::{Animation, El, Shape, Transition, Unit, els, part, with_animation, zstack};
use rustc_hash::FxHashMap;

use crate::env::LookCx;

/// Where the lines that say how far someone is were when they were last seen.
pub struct LinesSeen { parts: RefCell<FxHashMap<Rc<str>, f64>> }

pplay_base::shared!(LinesSeen);

impl LinesSeen {
    pub fn new() -> LinesSeen { LinesSeen { parts: RefCell::default() } }
    /// What a line starts from. One that nobody has seen yet doesn't move.
    pub fn start(&self, line: &str, part: f64) -> f64 { self.parts.borrow().get(line).copied().unwrap_or(part) }
    pub fn saw(&self, line: &Rc<str>, part: f64) { self.parts.borrow_mut().insert(line.clone(), part); }
}

impl Default for LinesSeen { fn default() -> Self { LinesSeen::new() } }

/// Shows a value as it was for as long as a film lies over the page, and goes over to what it is now once it can be seen again.
/// What changes on an open page changes at once.
/// - `start`: what it begins with. `None` for the value itself.
#[track_caller]
pub fn catches_up<V: Clone + PartialEq + 'static>(value: V, start: Option<V>, motion: Animation, is_seen: impl Fn(&V) + 'static, content: impl Fn(&V) -> El + 'static) -> El {
    let (is_seen, first) = (Rc::new(is_seen), start.unwrap_or_else(|| value.clone()));
    part(move |cx| {
        // From `free` on nothing lies over it any more.
        let (shown, free) = (cx.state(|| None::<V>), cx.keep(|| Cell::new(None::<Instant>)));
        let (is_under_film, is_still) = (cx.is_under_film(), cx.reduces_motion());
        let (value, first, is_seen) = (value.clone(), first.clone(), is_seen.clone());
        content(&shown.get().unwrap_or_else(|| first.clone())).task_id((value.clone(), is_under_film), move || {
            let (value, first, is_seen, free) = (value.clone(), first.clone(), is_seen.clone(), free.clone());
            async move {
                if shown.peek_with(Option::is_none) { shown.set(Some(first)) }
                if is_under_film { return free.set(None) }
                // The film takes a moment to go, and so does a page above this one.
                let end = free.get().unwrap_or_else(|| clock::now() + Duration::from_millis(450));
                free.set(Some(end));
                if shown.peek_with(|shown| shown.as_ref() != Some(&value)) {
                    exec::sleep_until(end).await;
                    with_animation((!is_still).then_some(motion), || shown.set(Some(value.clone())));
                }
                is_seen(&value);
            }
        })
    })
}

/// How far someone is, in a line that moves on from where it was last seen.
/// - `id`: the title and its video, and the place where the line stands. Another episode has another line.
#[track_caller]
pub fn moving_line(id: impl Into<Rc<str>>, part: f64, line: impl Fn(f64) -> El + 'static) -> El {
    let id: Rc<str> = id.into();
    let (start, seen) = (LinesSeen::shared().start(&id, part), id.clone());
    catches_up(part, Some(start), Animation::spring(0.55, 0.0), move |part| LinesSeen::shared().saw(&seen, *part), move |part| line(*part)).id(id)
}

/// The part of a line that is filled. It is as wide as the whole line and made smaller, so that nothing is laid out again while it moves.
#[track_caller]
pub fn filled_part(part: f64, width: f64, tone: Tone) -> El {
    // Never so short that nobody sees it.
    Shape::rounded(2.0).fill(tone).width(width).scale_xy(part.max(6.0 / width.max(6.0)).min(1.0), 1.0, Unit::LEADING)
}

/// A check that jumps into its place when something was watched to its end.
#[track_caller]
pub fn done_check(is_done: bool, check: impl Fn() -> El + 'static) -> El {
    let check = Rc::new(check);
    catches_up(is_done, None, DONE, |_| {}, move |is_done| {
        let (is_done, check) = (*is_done, check.clone());
        part(move |cx| { let is_still = cx.reduces_motion(); zstack(els![is_done.then(|| check().transition(done_coming(is_still)))]) })
    })
}

/// How that check jumps.
pub const DONE: Animation = Animation::spring(0.36, 0.45);
pub fn done_coming(is_still: bool) -> Transition { if is_still { Transition::Opacity } else { Transition::scale(0.3).and(Transition::Opacity) } }
