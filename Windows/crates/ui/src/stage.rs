//! A page without a window, with a clock that is turned by hand: for tests, and for pictures of pages.

use std::rc::Rc;
use std::time::Duration;

use pplay_base::{clock, exec};
use pplay_draw::{Point, Rect, Scene, Size, point, size};
use pplay_window::{Button, Event, Key, Mods, Pointer, WheelPhase};

use crate::cx::Cx;
use crate::el::El;
use crate::tree::{Tree, TreeCell, frame, needs_frame, settle};

pub struct Stage { pub tree: Rc<TreeCell>, pub scene: Scene, mods: Mods }

impl Stage {
    pub fn new(w: f64, h: f64, page: impl Fn(&mut Cx) -> El + 'static) -> Stage { Stage::scaled(size(w, h), 1.0, page) }
    /// - `scale`: pixels for each point.
    pub fn scaled(size: Size, scale: f64, page: impl Fn(&mut Cx) -> El + 'static) -> Stage {
        let mut stage = Stage { tree: Tree::new(size, scale, page), scene: Scene::default(), mods: Mods::default() };
        stage.draw();
        stage
    }

    /// One picture, as it is now. Returns whether another should follow at once.
    pub fn draw(&mut self) -> bool { exec::run_due(); settle(&self.tree, None); let more = frame(&self.tree, &mut self.scene); more || needs_frame(&self.tree) }

    /// Lets time go by, in steps of a sixtieth of a second, and draws each.
    pub fn pass(&mut self, seconds: f64) { let steps = (seconds * 60.0).ceil().max(1.0) as usize; for _ in 0..steps { clock::turn(Duration::from_secs_f64(seconds / steps as f64)); self.draw(); } }
    /// Until nothing moves any more, or so many seconds went by.
    pub fn rest(&mut self, most: f64) { let mut gone = 0.0; while gone < most { clock::turn(Duration::from_secs_f64(1.0 / 60.0)); gone += 1.0 / 60.0; if !self.draw() { break } } }

    /// Where something with this name or these words is.
    pub fn find(&self, name: &str) -> Option<Rect> { self.tree.borrow().find(name) }
    #[track_caller]
    pub fn at(&self, name: &str) -> Rect { self.find(name).unwrap_or_else(|| panic!("There is no “{name}”")) }

    pub fn send(&mut self, event: Event) -> bool { let used = crate::input::handle(&self.tree, &event).is_used; self.draw(); used }
    pub fn hover(&mut self, at: Point) { self.send(Event::Move { at, pointer: Pointer::Mouse, mods: self.mods }); }
    pub fn press(&mut self, at: Point, pointer: Pointer) { self.send(Event::Press { at, button: Button::Left, clicks: 1, pointer, mods: self.mods }); }
    pub fn move_to(&mut self, at: Point, pointer: Pointer) { self.send(Event::Move { at, pointer, mods: self.mods }); }
    pub fn release(&mut self, at: Point, pointer: Pointer) { self.send(Event::Release { at, button: Button::Left, pointer, mods: self.mods }); }
    #[track_caller]
    pub fn click(&mut self, name: &str) { let at = self.at(name).mid(); self.click_at(at) }
    pub fn click_at(&mut self, at: Point) { self.hover(at); self.press(at, Pointer::Mouse); self.release(at, Pointer::Mouse) }
    #[track_caller]
    pub fn right_click(&mut self, name: &str) {
        let at = self.at(name).mid();
        self.right_click_at(at)
    }
    pub fn right_click_at(&mut self, at: Point) {
        self.hover(at);
        for event in [Event::Press { at, button: Button::Right, clicks: 1, pointer: Pointer::Mouse, mods: self.mods }, Event::Release { at, button: Button::Right, pointer: Pointer::Mouse, mods: self.mods }] { self.send(event); }
    }
    /// A finger or the mouse that goes from one place to another in so many seconds.
    pub fn drag(&mut self, from: Point, to: Point, seconds: f64, pointer: Pointer) {
        self.press(from, pointer);
        for step in 1..=12 { let part = step as f64 / 12.0; clock::turn(Duration::from_secs_f64(seconds / 12.0)); self.move_to(point(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part), pointer) }
        self.release(to, pointer)
    }
    /// One notch of the wheel down is -120.
    pub fn wheel(&mut self, at: Point, dx: f64, dy: f64) -> bool { self.send(Event::Wheel { at, dx, dy, phase: WheelPhase::Notch, mods: self.mods }) }
    pub fn key(&mut self, key: Key) -> bool { self.key_with(key, Mods::default()) }
    pub fn key_with(&mut self, key: Key, mods: Mods) -> bool { let used = self.send(Event::KeyDown { key: key.clone(), repeats: false, mods }); self.send(Event::KeyUp { key, mods }); used }
    pub fn type_in(&mut self, text: &str) { self.send(Event::Text(text.into())); }
}
