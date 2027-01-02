//! What a pointer gets and a finger has no use for. Ported from `App/Platform/Pointer.swift`, as a Mac has it.

use std::cell::Cell;
use std::time::{Duration, Instant};

use pplay_base::clock;
use pplay_pictures::Icon;
use pplay_ui::{Animation, El, Scroll, Scroller, Shape, els, hstack, part, spacer};

use crate::env::LookCx;
use crate::look::{PlainPress, icon};
use crate::motion::Motion;

pub trait AnswersPointer {
    /// Goes a little darker under the pointer.
    fn answers_pointer(self) -> El;
}

impl AnswersPointer for El {
    #[track_caller]
    fn answers_pointer(self) -> El {
        part(move |cx| {
            let (is_over, is_enabled) = (cx.state(|| false), cx.is_enabled());
            self.clone().opacity(if is_over.get() && is_enabled { 0.82 } else { 1.0 }).animation(Motion::FADE, is_over.get()).on_hover(move |is| is_over.set(is))
        })
    }
}

/// How far a row moves for one click. Apart from the view, so that it can be tested.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowPlace {
    /// How far the row has moved, from 0.
    pub offset: f64,
    /// What can be seen of it, and all of it, with the margins at its ends.
    pub width: f64,
    pub whole: f64,
}

impl RowPlace {
    pub fn last(&self) -> f64 { (self.whole - self.width).max(0.0) }
    pub fn has_before(&self) -> bool { self.offset > 1.0 }
    pub fn has_after(&self) -> bool { self.offset < self.last() - 1.0 }
    /// Most of what is seen gives way, and the rest shows where one was.
    /// - `start`: where the row is still going. `None` for where it is.
    pub fn next(&self, way: f64, start: Option<f64>) -> f64 { (start.unwrap_or(self.offset) + way * self.width * 0.8).max(0.0).min(self.last()) }
}

/// A row that moves sideways, with arrows at its ends while the pointer is on it. Many mice have a wheel for up and down only.
/// - `size`: of the disc behind an arrow, 40 usually.
#[track_caller]
pub fn with_arrows(row: Scroll, size: f64) -> El { with_arrows_by(row, size, None) }

/// - `scroller`: of whoever else moves the row.
#[track_caller]
pub fn with_arrows_by(row: Scroll, size: f64, scroller: Option<Scroller>) -> El {
    part(move |cx| {
        let own = cx.keep(Scroller::default);
        let (scroller, is_over, ends) = (scroller.clone().unwrap_or_else(|| (*own).clone()), cx.state(|| false), cx.state(|| (false, false)));
        // Where the last click sends the row, which way, and until when it is on its way. Nothing is drawn again for this.
        let (place, going) = (cx.keep(|| Cell::new(RowPlace::default())), cx.keep(|| Cell::new(None::<(f64, f64, Instant)>)));
        let (is_still, (before, after)) = (cx.reduces_motion(), ends.get());
        let arrow = |show: Icon, way: f64, shows: bool| {
            let (scroller, place, going) = (scroller.clone(), place.clone(), going.clone());
            row_arrow(show, size, move || {
                // Another click meanwhile goes on from there, so quick ones go all the way.
                let now = clock::now();
                let start = going.get().filter(|going| going.1 == way && now < going.2).map(|going| going.0);
                let target = place.get().next(way, start);
                going.set(Some((target, way, now + Duration::from_millis(400))));
                scroller.to(target, (!is_still).then_some(Animation::spring(0.4, 0.0)));
            }).opacity(if shows { 1.0 } else { 0.0 }).allows_hit_testing(shows).animation(Motion::FADE, shows).accessibility_hidden(true)
        };
        let (over, known) = (is_over.get() && !row.is_disabled(), place.clone());
        row.clone().scroller(&scroller).on_scroll(move |at| {
            let now = RowPlace { offset: at.offset, width: at.seen, whole: at.whole };
            known.set(now);
            let now = (now.has_before(), now.has_after());
            if ends.peek() != now { ends.set(now) }
        }).el()
            .overlay(hstack(0.0, els![arrow(Icon::Back, -1.0, over && before), spacer(0.0), arrow(Icon::Right, 1.0, over && after)]))
            .on_hover(move |is| is_over.set(is))
    })
}

#[track_caller]
fn row_arrow(show: Icon, size: f64, act: impl Fn() + 'static) -> El {
    PlainPress::PRESS.button(act, part(move |cx| {
        let theme = cx.theme();
        icon(show, (size * 0.5).round()).fg(theme.text).frame(size, size).back(theme.sheet, Shape::Circle).overlay(Shape::Circle.border(theme.line, 1.0)).content_shape(Shape::Circle)
    })).pad_x(10.0)
}
