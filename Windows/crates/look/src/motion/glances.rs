//! A pointer that rests on a card gets a larger one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_base::exec::millis;
use pplay_base::{Setting, Signal, Task, spawn};
use pplay_logic::core::Poster;
use pplay_logic::look::Measures;
use pplay_ui::{Align, Animation, El, Insets, Rect, Transition, els, geometry, part, rect, unit, zstack};

use crate::env::{LookCx, Themes};
use crate::motion::{Motion, Openings, PageOrigin};

/// A pointer that rests on a card gets a larger one with the title's wide artwork, what it is about and its buttons, without opening its page.
/// A finger never sees any of this.
pub struct Glances {
    now: Signal<Option<Glance>>,
    resting: RefCell<Option<(String, Task)>>,
    next: Cell<u64>,
    asks: RefCell<Option<Rc<dyn Fn(&Poster)>>>,
}

pplay_base::shared!(Glances);

#[derive(Clone)]
pub struct Glance {
    pub id: u64,
    pub poster: Poster,
    /// The card it comes out of.
    pub origin: PageOrigin,
    /// Opens the title's page in the card's own place.
    pub open: Rc<dyn Fn(PageOrigin)>,
}

impl PartialEq for Glance { fn eq(&self, other: &Self) -> bool { self.id == other.id } }

impl Glances {
    pub const IS_WANTED: Setting<bool> = Setting::new("ShowsGlances", true);

    /// Someone who only passes over a card doesn't want to know more. What is to be shown is asked for a little earlier.
    const ASKS: u64 = 250;
    const WAITS: u64 = 400;

    fn new() -> Glances { Glances { now: Signal::new(None), resting: RefCell::default(), next: Cell::new(0), asks: RefCell::default() } }

    pub fn now(&self) -> Option<Glance> { self.now.get() }
    pub fn is_open(&self) -> bool { self.now.peek_with(Option::is_some) }
    /// What asks for more about a title before it is shown. The app sets it: `HomeShelf::tell_more`.
    pub fn asks_with(&self, ask: impl Fn(&Poster) + 'static) { *self.asks.borrow_mut() = Some(Rc::new(ask)) }

    /// The pointer came to a card.
    pub fn rest(&'static self, poster: &Poster, origin: impl Fn() -> Option<PageOrigin> + 'static, open: impl Fn(PageOrigin) + 'static) {
        if !Glances::IS_WANTED.peek() || self.is_open() || Openings::shared().is_busy() { return }
        self.stop_waiting();
        let (id, poster) = (poster.id.clone(), poster.clone());
        let task = spawn(async move {
            millis(Glances::ASKS).await;
            let ask = self.asks.borrow().clone();
            if let Some(ask) = ask { ask(&poster) }
            millis(Glances::WAITS).await;
            // The card may have moved on below the pointer, or gone.
            if self.is_open() || Openings::shared().is_busy() { return }
            let Some(origin) = origin() else { return };
            self.now.set(Some(Glance { id: self.next.replace(self.next.get() + 1), poster, origin, open: Rc::new(open) }));
        });
        *self.resting.borrow_mut() = Some((id, task));
    }

    /// It left the card before anything was shown.
    pub fn leave(&self, poster: &Poster) { let is_it = self.resting.borrow().as_ref().is_some_and(|resting| resting.0 == poster.id); if is_it { self.stop_waiting() } }

    pub fn close(&self) { self.stop_waiting(); if self.is_open() { self.now.set(None) } }

    fn stop_waiting(&self) { let resting = self.resting.borrow_mut().take(); if let Some((_, wait)) = resting { wait.cancel() } }
}

pub trait Previews {
    /// Shows more about a title when a pointer rests here.
    /// - `poster`: `None` where there is nothing more to show.
    fn previews(self, poster: Option<Poster>, origin: impl Fn() -> Option<PageOrigin> + 'static, open: impl Fn(PageOrigin) + 'static) -> El;
}

impl Previews for El {
    #[track_caller]
    fn previews(self, poster: Option<Poster>, origin: impl Fn() -> Option<PageOrigin> + 'static, open: impl Fn(PageOrigin) + 'static) -> El {
        let Some(poster) = poster else { return self };
        let (left, origin, open) = (poster.clone(), Rc::new(origin), Rc::new(open));
        self.on_hover(move |is_on| if is_on { let (origin, open) = (origin.clone(), open.clone()); Glances::shared().rest(&poster, move || origin(), move |from| open(from)) } else { Glances::shared().leave(&poster) })
            .on_disappear(move || Glances::shared().leave(&left))
    }
}

/// Where the preview goes, apart from the view, so that it can be tested.
pub struct GlancePlace;

impl GlancePlace {
    pub const EDGE: f64 = 12.0;
    /// Its words and buttons, below the artwork.
    pub const FOOT: f64 = 148.0;

    /// - `card`: what it comes out of.
    /// - `room`: what the window has for it, without the bar at its top.
    /// - `growth`: as in [`Measures`]. It grows with the cards, or the pointer would stand beside it on the edge of a wide one, which closes it.
    /// - `foot`: [`GlancePlace::FOOT`] with its words as large as they are there.
    pub fn area(card: Rect, room: Rect, growth: f64, foot: f64) -> Rect {
        let edge = GlancePlace::EDGE;
        let width = (card.w * 1.3).max(320.0 * growth).min(420.0 * growth).min(room.w - 2.0 * edge).round();
        let height = (width * 9.0 / 16.0).round() + foot;
        let x = (card.mid_x() - width / 2.0).max(room.x + edge).min(room.max_x() - edge - width);
        let y = (card.mid_y() - height / 2.0).max(room.y + edge).min((room.max_y() - edge - height).max(room.y + edge));
        rect(x.round(), y.round(), width, height)
    }
}

/// Lays the preview over the pages. There is nothing of it until a pointer rests on a card.
/// - `card`: what the preview looks like, in the size it gets, and how high the part below its artwork is.
#[track_caller]
pub fn with_glances(pages: El, card: impl Fn(&Glance, pplay_ui::Size, f64) -> El + 'static) -> El {
    let card = Rc::new(card);
    // Where the preview is, for as long as there is one.
    let place = Rc::new(Cell::new(None::<Rect>));
    let (watched, left) = (place.clone(), place.clone());
    let layer = geometry(move |window, _| {
        let (whole, card, place) = (window.global, card.clone(), place.clone());
        part(move |cx| {
            let (is_still, measures) = (cx.reduces_motion(), cx.measures());
            let now = Glances::shared().now();
            let id = now.as_ref().map(|now| now.id);
            let shown = now.map(|now| {
                let from = now.origin.area;
                let (from, bar) = (rect(from.x - whole.x, from.y - whole.y, from.w, from.h), Measures::TOP_BAR);
                let foot = (GlancePlace::FOOT * measures.letters()).round();
                let area = GlancePlace::area(from, rect(0.0, bar, whole.w, whole.h - bar), measures.growth(), foot);
                place.set(Some(rect(area.x - 8.0, area.y - 8.0, area.w + 16.0, area.h + 16.0)));
                // It grows out of the middle of its card, so it has to be laid out where it is. An offset would leave the middle elsewhere.
                let middle = unit(from.mid_x() / area.max_x(), from.mid_y() / area.max_y());
                card(&now, area.size(), foot).themed(now.origin.tint).insets(Insets::new(area.y, 0.0, 0.0, area.x))
                    .transition(if is_still { Transition::Opacity } else { Transition::Scale { scale: 0.72, anchor: middle }.and(Transition::Opacity) }).id(now.id)
            });
            if shown.is_none() { place.set(None) }
            zstack(els![shown]).align(Align::TOP_LEADING).fill_all(Align::TOP_LEADING).animation(if is_still { Motion::FADE } else { Animation::spring(0.28, 0.12) }, id)
        })
    });
    // It closes when the pointer leaves it, or moves the page below it.
    zstack(els![pages, layer.accessibility_hidden(true)])
        .on_hover_at(move |at| if let Some(area) = watched.get() && at.is_none_or(|at| !area.contains(at)) { Glances::shared().close() })
        .on_wheel_seen(move || if left.get().is_some() { Glances::shared().close() })
}
