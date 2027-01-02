//! Which touches, clicks and keys on the film itself count, and what each does.

use super::{FilmKey, Fingers, KeyCap, Swipe};
use pplay_base::{TaskSlot, exec};
use pplay_draw::geom::{Point, Size, rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Someone is there. Comes with every touch.
    Somewhere,
    /// One tap, for the controls.
    Once,
    Play,
    More,
    /// Fingers did something with the film themselves.
    Did,
    /// The film was swiped away.
    Leave,
    Key(FilmKey),
    /// So many tenths into the film.
    Tenth(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer { Finger, Mouse }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Once,
    Twice,
    WithTwo,
    /// Three fingers, twice.
    WithThree,
    /// One finger that moves, or two on a trackpad.
    Pan,
    Hold,
    Pinch,
    /// The second button of a mouse. Of a finger nobody asks a button, so every tap on the film could open More.
    Second,
}

pub struct FilmTouches {
    pub fingers: Rc<Fingers>,
    /// Nothing else is on the screen that needs them.
    pub takes_keys: Cell<bool>,
    /// The picture is there, and nothing lies over it.
    pub moves_picture: Cell<bool>,
    act: RefCell<Rc<dyn Fn(Act)>>,
    held_at: Cell<f64>,
    /// One tap at a side, which may become two.
    waiting: TaskSlot,
    /// The tap is a click on a trackpad or a mouse.
    by_pointer: Cell<bool>,
}

impl FilmTouches {
    /// How soon the second of two taps comes. The system waits longer, and every single tap would feel slow.
    pub const GAP: Duration = Duration::from_millis(250);
    /// Seconds until a finger holds.
    pub const HOLD: f64 = 0.35;

    pub fn new(fingers: Rc<Fingers>, act: impl Fn(Act) + 'static) -> Rc<FilmTouches> {
        let all = Rc::new(FilmTouches {
            fingers, takes_keys: Cell::new(false), moves_picture: Cell::new(false), act: RefCell::new(Rc::new(act)), held_at: Cell::new(0.0), waiting: TaskSlot::new(),
            by_pointer: Cell::new(false),
        });
        let this = Rc::downgrade(&all);
        all.fingers.on_leave(move || if let Some(this) = this.upgrade() { this.act(Act::Leave) });
        all
    }

    fn act(&self, act: Act) {
        let to = self.act.borrow().clone();
        to(act);
    }

    // Which touches count

    /// - `part`: where it is, from 0 at the left edge to 1 at the right.
    /// - `taps`: how many it is in a row, as the system counts them.
    pub fn receives(&self, gesture: Gesture, part: f64, taps: u32, pointer: Pointer) -> bool {
        if gesture == Gesture::Once { self.by_pointer.set(pointer == Pointer::Mouse) }
        if gesture == Gesture::Second && pointer != Pointer::Mouse { return false }
        if self.fingers.is_locked.peek() { return gesture == Gesture::Once }
        let is_at_side = Swipe::side(part).is_some();
        // While it skips, every tap counts by itself, and at once.
        if self.fingers.is_skipping(part) { return gesture != Gesture::Twice }
        match gesture {
            // The second tap at a side belongs to the two. A click in the middle has done all there is to do.
            Gesture::Once => !is_at_side || taps != 2,
            Gesture::Twice => is_at_side || pointer != Pointer::Mouse,
            _ => true,
        }
    }

    /// Whether it may begin. Neither of one and two taps waits for the other.
    /// - `began`: where the finger was first.
    pub fn may_begin(&self, gesture: Gesture, began: Point, size: Size) -> bool {
        if self.fingers.is_locked.peek() { return gesture == Gesture::Once }
        gesture != Gesture::Pan || Swipe::is_free(began, rect(0.0, 0.0, size.w, size.h))
    }

    pub fn touches_began(&self) {
        // Also for a swipe or several fingers, which do nothing else then.
        if self.fingers.is_locked.peek() { self.fingers.offer_unlock() }
        self.act(Act::Somewhere);
    }

    // What they do

    pub fn tapped(self: &Rc<Self>, part: f64) {
        self.waiting.cancel();
        let one = if self.by_pointer.get() { Act::Play } else { Act::Once };
        if self.fingers.is_locked.peek() {
            self.fingers.tapped(part);
            return;
        }
        if self.fingers.tapped(part) { return self.act(Act::Did) }
        // Two in the middle play or pause, and the second one puts the controls back as they were.
        if Swipe::side(part).is_none() { return self.act(one) }
        let this = Rc::downgrade(self);
        self.waiting.start(async move {
            exec::sleep(FilmTouches::GAP).await;
            if let Some(this) = this.upgrade() { this.act(one) }
        });
    }

    pub fn tapped_twice(&self, part: f64) {
        self.waiting.cancel();
        self.fingers.tapped_twice(part);
        if !self.fingers.is_locked.peek() { self.act(Act::Did) }
    }

    pub fn tapped_with_two(&self) { self.act(Act::Play) }
    pub fn tapped_with_three(&self) { self.act(Act::More) }
    pub fn clicked_second(&self) { self.act(Act::More) }

    /// - `now`: where the finger is, and `moved` how far it came.
    /// - `touches`: how many fingers are on the screen. None with two fingers on a trackpad, which has no weight to hold and let go.
    pub fn swipe_began(&self, now: Point, moved: Point, width: f64, touches: usize) {
        self.waiting.cancel();
        self.fingers.swipe_begins((now.x - moved.x) / width.max(1.0), self.moves_picture.get() && touches > 0);
        self.act(Act::Did);
        self.swiped(moved, width);
    }

    pub fn swiped(&self, moved: Point, width: f64) { self.fingers.swipes(moved.x, moved.y, width) }
    /// - `speed`: down, or `None` when the system took the finger.
    pub fn swipe_ended(&self, speed: Option<f64>) { self.fingers.swipe_ends(speed.is_some(), speed.unwrap_or(0.0)) }

    pub fn hold_began(&self, y: f64) {
        self.waiting.cancel();
        self.held_at.set(y);
        self.fingers.holds();
    }

    pub fn hold_moved(&self, y: f64) { self.fingers.holds_up(self.held_at.get() - y) }
    pub fn hold_ended(&self) { self.fingers.lets_go() }

    pub fn pinch_began(&self) {
        self.waiting.cancel();
        self.fingers.pinch_begins(self.moves_picture.get());
    }

    pub fn pinched(&self, scale: f64) { self.fingers.pinches(scale) }
    /// - `speed`: how much larger it would be after a second, or `None` when the system took the fingers.
    pub fn pinch_ended(&self, scale: f64, speed: Option<f64>) { self.fingers.pinch_ends(scale, speed.unwrap_or(0.0), speed.is_some()) }

    /// The film is no longer on the screen.
    pub fn went(&self) { self.waiting.cancel() }

    // Keys

    /// True if the key is the film's. Only without Control, Alt and the like.
    /// - `is_repeat`: it is still held. Whoever rests a finger on the space bar wants one pause.
    pub fn pressed(&self, key: KeyCap, is_repeat: bool) -> bool {
        if !self.takes_keys.get() { return false }
        let found = FilmKey::of(key);
        if self.fingers.is_locked.peek() {
            if found != Some(FilmKey::Close) { return false }
            if !is_repeat { self.act(Act::Key(FilmKey::Close)) }
            return true;
        }
        match (found, FilmKey::tenth(key)) {
            (Some(found), _) => if !is_repeat || found.repeats() { self.act(Act::Key(found)) },
            (None, Some(number)) => if !is_repeat { self.act(Act::Tenth(number)) },
            (None, None) => return false,
        }
        true
    }
}
