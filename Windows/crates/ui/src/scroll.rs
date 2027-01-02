//! Pages and rows that move below a window of their own, Swift's `ScrollView`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use pplay_draw::{Axis, Insets, Unit};

use crate::anim::{Animation, Way};
use crate::el::{El, Kind, node};
use crate::tree::{NodeId, TreeCell};

#[derive(Clone)]
pub struct ScrollSpec {
    pub axis: Axis,
    /// At its ends, moved along with what is in it. Swift's `.contentMargins(_:for: .scrollContent)`.
    pub margins: Insets,
    /// What is in it can be seen outside of it too. Swift's `.scrollClipDisabled()`.
    pub spills: bool,
    pub shows_bar: bool,
    pub is_disabled: bool,
    /// It comes to rest with one of its elements at its edge. Swift's `.scrollTargetBehavior(.viewAligned)`, or `.paging` for whole pages.
    pub rests: Rest,
    pub reader: Option<Scroller>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rest { #[default] Anywhere, OnElement, OnPage }

impl PartialEq for ScrollSpec {
    fn eq(&self, other: &Self) -> bool {
        self.axis == other.axis && self.margins == other.margins && self.spills == other.spills && self.shows_bar == other.shows_bar && self.is_disabled == other.is_disabled && self.rests == other.rests
    }
}

/// Something that scrolls. `scroll(Axis::Down, page).no_bar()…`
#[track_caller]
pub fn scroll(axis: Axis, content: impl Into<El>) -> Scroll {
    Scroll { spec: ScrollSpec { axis, margins: Insets::ZERO, spills: false, shows_bar: true, is_disabled: false, rests: Rest::Anywhere, reader: None }, content: content.into(), at: std::panic::Location::caller() }
}

#[derive(Clone)]
pub struct Scroll { spec: ScrollSpec, content: El, at: &'static std::panic::Location<'static> }

/// Where something that scrolls is, in points: how far it has moved from its start, how much of it can be seen, and how long all of it is with the
/// margins at its ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollPlace { pub offset: f64, pub seen: f64, pub whole: f64 }

impl Scroll {
    pub fn margins(mut self, margins: Insets) -> Self { self.spec.margins = margins; self }
    pub fn no_bar(mut self) -> Self { self.spec.shows_bar = false; self }
    pub fn spills(mut self) -> Self { self.spec.spills = true; self }
    pub fn disabled(mut self, is: bool) -> Self { self.spec.is_disabled = is; self }
    pub fn rests(mut self, on: Rest) -> Self { self.spec.rests = on; self }
    /// What moves it and knows where it is.
    pub fn scroller(mut self, scroller: &Scroller) -> Self { self.spec.reader = Some(scroller.clone()); self }
    /// Told where it is, at every step. Swift's `.onScrollGeometryChange`.
    #[track_caller]
    pub fn on_scroll(mut self, act: impl Fn(ScrollPlace) + 'static) -> Self {
        let (margins, axis) = (self.spec.margins, self.spec.axis);
        self.content = self.content.on_geometry_change(move |geo| match axis {
            Axis::Down => ScrollPlace { offset: margins.top - geo.in_scroll.y, seen: geo.scroll_size.h, whole: geo.size.h + margins.top + margins.bottom },
            Axis::Across => ScrollPlace { offset: margins.leading - geo.in_scroll.x, seen: geo.scroll_size.w, whole: geo.size.w + margins.leading + margins.trailing },
        }, move |place| act(*place));
        self
    }
    pub fn is_disabled(&self) -> bool { self.spec.is_disabled }
    #[track_caller]
    pub fn el(self) -> El { let _ = self.at; node(Kind::Scroll(Rc::new(self.spec)), vec![self.content]) }
}

impl From<Scroll> for El { #[track_caller] fn from(scroll: Scroll) -> El { scroll.el() } }
impl crate::el::IntoEls for Scroll { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize) { self.el().push_into(all, slot) } }

/// Moves something that scrolls, and says where it is. Make one with `cx.keep(Scroller::default)`. Swift's `ScrollViewReader` and `ScrollPosition`.
#[derive(Clone, Default)]
pub struct Scroller(pub(crate) Rc<ScrollerInner>);

/// The same one, rather than one like it.
impl PartialEq for Scroller { fn eq(&self, other: &Self) -> bool { Rc::ptr_eq(&self.0, &other.0) } }

#[derive(Default)]
pub(crate) struct ScrollerInner { pub node: Cell<Option<(NodeId, u32)>>, pub tree: RefCell<Weak<TreeCell>>, /// Asked for before it was there.
    pub wish: RefCell<Option<Wish>> }

#[derive(Clone)]
pub(crate) enum Wish { To(f64, Option<Animation>), Element(u64, Unit, Option<Animation>), Edge(bool, Option<Animation>) }

impl Scroller {
    /// To so many points from its start.
    pub fn to(&self, offset: f64, animation: impl Into<Option<Animation>>) { self.ask(Wish::To(offset, animation.into())) }
    /// Until the element with this `.id(…)` or `.name(…)` stands at this place of it. Swift's `scrollTo(_:anchor:)`.
    pub fn to_element(&self, id: impl std::hash::Hash, anchor: Unit, animation: impl Into<Option<Animation>>) { self.ask(Wish::Element(crate::el::Key::id(id).number(), anchor, animation.into())) }
    pub fn to_start(&self, animation: impl Into<Option<Animation>>) { self.ask(Wish::Edge(false, animation.into())) }
    pub fn to_end(&self, animation: impl Into<Option<Animation>>) { self.ask(Wish::Edge(true, animation.into())) }

    fn ask(&self, wish: Wish) {
        *self.0.wish.borrow_mut() = Some(wish);
        if let Some(tree) = self.0.tree.borrow().upgrade() { crate::tree::ask_for_frame(&tree) }
    }

    fn look<R>(&self, look: impl FnOnce(&ScrollState) -> R) -> Option<R> {
        let (id, age) = self.0.node.get()?;
        let tree = self.0.tree.borrow().upgrade()?;
        let tree = tree.try_borrow().ok()?;
        if !tree.is_there(id, age) { return None }
        tree.scroll_state(id).map(look)
    }
    /// How far it is from its start, in points.
    pub fn offset(&self) -> f64 { self.look(|state| state.offset).unwrap_or(0.0) }
    /// How far it can go.
    pub fn most(&self) -> f64 { self.look(|state| state.most()).unwrap_or(0.0) }
    /// How much of it can be seen at once.
    pub fn seen(&self) -> f64 { self.look(|state| state.seen).unwrap_or(0.0) }
}

/// What one that is there keeps.
#[derive(Default)]
pub(crate) struct ScrollState {
    /// What is shown now. Past the ends while a finger pulls it there, or it comes back.
    pub offset: f64,
    pub content: f64,
    pub seen: f64,
    pub way: Option<Way>,
    /// Where a wheel wants it. Notches add up here while the page follows.
    pub wanted: Option<f64>,
    /// Points for each second, while a finger or two fingers move it.
    pub speed: f64,
    pub is_held: bool,
    pub moved: Option<Instant>,
    /// Pulled past its end by this much, before the page gives way.
    pub pulled: f64,
}

/// How a page follows a notch of the wheel: at once, and then softly to rest.
pub(crate) const NOTCH: Animation = Animation::spring(0.28, 0.0);
/// How it goes back from past its end.
pub(crate) const BACK: Animation = Animation::spring(0.42, 0.0);

impl ScrollState {
    pub fn most(&self) -> f64 { (self.content - self.seen).max(0.0) }
    fn within(&self, offset: f64) -> f64 { offset.clamp(0.0, self.most()) }

    pub fn go(&mut self, to: f64, animation: Option<Animation>, now: Instant) {
        let to = self.within(to);
        self.wanted = None;
        match animation {
            Some(animation) if (to - self.offset).abs() > 0.01 => self.way = Some(Way::new(&[self.offset], &[to], animation, now, self.way.as_ref())),
            _ => { self.way = None; self.offset = to }
        }
    }

    /// One notch of a wheel, or a part of one. Returns whether the page had anywhere to go.
    pub fn notch(&mut self, by: f64, now: Instant) -> bool {
        let from = self.wanted.unwrap_or(self.offset);
        let to = self.within(from - by);
        if (to - from).abs() < 0.01 && self.wanted.is_none() { return false }
        self.wanted = Some(to);
        self.way = Some(Way::new(&[self.offset], &[to], NOTCH, now, self.way.as_ref()));
        true
    }

    /// A finger on the screen, or two on a trackpad, that hold the page.
    pub fn drag(&mut self, by: f64, now: Instant) {
        (self.way, self.wanted, self.is_held) = (None, None, true);
        if let Some(moved) = self.moved {
            let time = now.saturating_duration_since(moved).as_secs_f64().max(0.001);
            let speed = -by / time;
            self.speed += (speed - self.speed) * (time * 30.0).min(1.0);
        }
        self.moved = Some(now);
        let free = self.offset - by;
        let inside = self.within(self.offset);
        if free == self.within(free) && self.offset == inside { self.offset = free; self.pulled = 0.0; return }
        // Past the end it follows less and less, as if it hung on a rubber band.
        if self.pulled == 0.0 { self.pulled = loosen(self.offset - inside, self.seen) }
        self.pulled -= by;
        let edge = if self.pulled < 0.0 && inside <= self.most() / 2.0 || self.most() == 0.0 && self.pulled < 0.0 { 0.0 } else { self.most() };
        if (edge == 0.0 && self.pulled > 0.0 && self.most() > 0.0) || (edge != 0.0 && self.pulled < 0.0) { self.offset = self.within(edge + self.pulled); self.pulled = 0.0; return }
        self.offset = edge + band(self.pulled, self.seen);
    }

    /// Everything let go. It rolls on with its speed.
    /// - `stop`: where it may come to rest, from where it would.
    pub fn let_go(&mut self, rolls: bool, now: Instant, stop: impl FnOnce(f64) -> f64) {
        (self.is_held, self.pulled) = (false, 0.0);
        let speed = if self.moved.is_some_and(|moved| now.saturating_duration_since(moved).as_secs_f64() < 0.06) && rolls { self.speed } else { 0.0 };
        (self.moved, self.speed) = (None, 0.0);
        let inside = self.within(self.offset);
        if inside != self.offset { self.way = Some(Way::new(&[self.offset], &[inside], BACK, now, None).with_velocity(&[speed * 0.3])); return }
        // As far as iOS would let it roll: its speed falls by 0.2 percent each millisecond.
        let end = stop(self.within(self.offset + speed * 0.499));
        let end = self.within(end);
        if (end - self.offset).abs() < 0.5 { if end != self.offset { self.offset = end } return }
        let time = (1.2 + (speed.abs() / 4000.0).min(0.9)) * if speed == 0.0 { 0.35 } else { 1.0 };
        self.way = Some(Way::new(&[self.offset], &[end], Animation::spring(time, 0.0), now, None).with_velocity(&[speed]));
    }

    /// One step further. Returns whether it still moves.
    pub fn step(&mut self, now: Instant) -> bool {
        let Some(way) = &self.way else { return false };
        let (at, is_over) = way.at(now);
        self.offset = at[0];
        if is_over { self.way = None; self.wanted = None }
        true
    }

    /// The page got longer or shorter.
    pub fn fit(&mut self) -> bool {
        if self.is_held || self.way.as_ref().is_some_and(|way| way.end()[0] <= self.most()) { return false }
        let inside = self.within(self.offset);
        if inside == self.offset { return false }
        (self.offset, self.way, self.wanted) = (inside, None, None);
        true
    }
}

fn band(pulled: f64, seen: f64) -> f64 { let seen = seen.max(1.0); pulled.signum() * (1.0 - 1.0 / (pulled.abs() * 0.55 / seen + 1.0)) * seen }
fn loosen(shown: f64, seen: f64) -> f64 { let seen = seen.max(1.0); let part = (shown.abs() / seen).min(0.99); shown.signum() * (1.0 / (1.0 - part) - 1.0) * seen / 0.55 }

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn notches_add_up() {
        let start = Instant::now();
        let mut page = ScrollState { content: 2000.0, seen: 500.0, ..Default::default() };
        assert!(page.notch(-120.0, start));
        page.step(start + Duration::from_millis(50));
        assert!(page.offset > 10.0 && page.offset < 120.0);
        assert!(page.notch(-120.0, start + Duration::from_millis(50)));
        page.step(start + Duration::from_secs(3));
        assert_eq!(page.offset, 240.0);
        assert!(!page.step(start + Duration::from_secs(4)));
        assert!(page.notch(500.0, start + Duration::from_secs(4)));
        page.step(start + Duration::from_secs(9));
        assert_eq!(page.offset, 0.0);
        assert!(!page.notch(120.0, start + Duration::from_secs(9)), "at its start it goes no further, so the page around it can");
    }

    #[test]
    fn a_finger_pulls_it_past_its_end_and_it_comes_back() {
        let start = Instant::now();
        let mut page = ScrollState { content: 2000.0, seen: 500.0, ..Default::default() };
        for step in 0..20 { page.drag(10.0, start + Duration::from_millis(step * 8)) }
        assert!(page.offset < -50.0 && page.offset > -200.0, "{}", page.offset);
        page.let_go(true, start + Duration::from_millis(160), |end| end);
        page.step(start + Duration::from_secs(5));
        assert_eq!(page.offset, 0.0);
        for step in 0..10 { page.drag(-20.0, start + Duration::from_millis(6000 + step * 8)) }
        assert!((page.offset - 200.0).abs() < 1e-6);
        page.let_go(true, start + Duration::from_millis(6080), |end| end);
        page.step(start + Duration::from_secs(12));
        assert!(page.offset > 500.0, "it rolls on: {}", page.offset);
    }
}
