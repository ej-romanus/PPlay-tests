//! What the player does with a pointer: it follows it, hides it along with the controls, and hears a wheel and two fingers on a trackpad. And the buttons that
//! only a window has.

use std::cell::{Cell, RefCell};

use pplay_logic::player::touch::{Fingers, ScrollKeys, Volume};
use pplay_window::WheelPhase;

use crate::player::{PlayerState, slider};
use crate::prelude::*;

/// A click anywhere on the picture. The first of two would pause the film for a moment, so it waits a little. That is shorter than Windows gives a double click,
/// or every pause would feel slow.
pub struct ClickArea { pub on_click: Act, pub on_double_click: Act }

impl ClickArea { const WAITS: u64 = 220; }

impl View for ClickArea {
    fn body(&self, cx: &mut Cx) -> El {
        let (click, acted) = (cx.task_slot(), cx.keep(|| Cell::new(false)));
        let (waits, has_acted, on_click) = (click.clone(), acted.clone(), self.on_click.clone());
        let (first, second) = (self.on_click.clone(), self.on_double_click.clone());
        color(Color::CLEAR).content_shape(Shape::RECT).on_tap(move || {
            has_acted.set(false);
            let (acted, on_click) = (has_acted.clone(), on_click.clone());
            waits.start(async move { millis(ClickArea::WAITS).await; acted.set(true); on_click() });
        }).on_tap_at(2, move |_| {
            click.cancel();
            // Takes the first one back.
            if acted.take() { first() }
            second();
        })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.on_click, &other.on_click) && Rc::ptr_eq(&self.on_double_click, &other.on_double_click) }
}

/// Two fingers on a trackpad, or a mouse's wheel, over the film.
pub struct ScrollWatch {
    fingers: Rc<Fingers>,
    wheel: RefCell<ScrollKeys>,
    /// How far two fingers have come, to the right and down, while they are on the trackpad.
    moved: Cell<Option<Point>>,
}

impl ScrollWatch {
    /// A notch of a wheel, in points.
    const NOTCH: f64 = 120.0;

    pub fn new(fingers: &Rc<Fingers>) -> ScrollWatch { ScrollWatch { fingers: fingers.clone(), wheel: RefCell::default(), moved: Cell::new(None) } }

    /// - `x`, `y`: where a page's content would go, positive to the right and down, which is where the fingers go with Windows' usual setting.
    pub fn scrolled(&self, state: &PlayerState, x: f64, y: f64, phase: WheelPhase, width: f64) {
        match phase {
            // What rolls on after the fingers have left would go much further than they meant.
            WheelPhase::Rolling => {}
            WheelPhase::Notch => {
                // Mice that scroll finely send parts of a notch.
                let (x, y) = (-x / ScrollWatch::NOTCH, y / ScrollWatch::NOTCH);
                let is_fine = x.abs().max(y.abs()) < 0.99;
                let keys = if is_fine { self.wheel.borrow_mut().keys(x * 90.0, y * 18.0, true) } else { self.wheel.borrow_mut().keys(x, y, false) };
                if let Some((key, count)) = keys { for _ in 0..count { state.press(key) } }
            }
            WheelPhase::Began => {
                self.ends(false);
                self.moved.set(Some(point(0.0, 0.0)));
                // From the right half, which has the volume. A computer has no brightness to change.
                self.fingers.swipe_begins(1.0, false);
                self.moves(x, y, width);
            }
            WheelPhase::Moved => self.moves(x, y, width),
            WheelPhase::Ended => { self.moves(x, y, width); self.ends(true) }
        }
    }

    fn moves(&self, x: f64, y: f64, width: f64) {
        let Some(before) = self.moved.get() else { return };
        let now = point(before.x + x, before.y + y);
        self.moved.set(Some(now));
        self.fingers.swipes(now.x, now.y, width);
    }

    pub fn ends(&self, is_meant: bool) { if self.moved.take().is_some() { self.fingers.swipe_ends(is_meant, 0.0) } }
}

/// Where the pointer was last, so that only what moves it counts.
#[derive(Default)]
pub struct Pointed(Cell<Option<Point>>);

impl Pointed {
    /// Views that come and go below a still pointer count as movement too, so it has to have moved.
    pub fn moved(&self, place: Option<Point>) -> bool {
        let Some(last) = self.0.replace(place) else { return false };
        place.is_some_and(|place| f64::hypot(place.x - last.x, place.y - last.y) > 1.0)
    }
}

/// The film's volume, next to the other controls.
pub struct VolumeControl { pub state: Rc<PlayerState> }

impl View for VolumeControl {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, theme) = (self.state.clone(), cx.theme());
        let (volume, slides) = (state.model.choices.with(|choices| choices.volume), state.clone());
        let label: Rc<str> = if volume == 0.0 { tr!("Unmute") } else { tr!("Mute") }.into();
        hstack(4.0, els![
            icon(if volume == 0.0 { Icon::Soundoff } else { Icon::Sound }, 22.0).still().frame(44.0, 44.0).content_shape(Shape::RECT)
                .press_button(move || { Volume::toggle_mute(&state.model); state.touch() }).accessibility_label(label.clone()).help(label),
            slider(volume, (0.0, 1.0), theme.dock_accent, tr!("Volume"), move |volume| { Volume::set(volume, &slides.model); slides.touch() }).width(90.0),
        ])
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) }
}

/// The whole screen, or a window again.
#[track_caller]
pub fn full_screen_button(is_big: bool) -> El {
    part(move |_| {
        let label: Rc<str> = if MainWindow::shared().fills_screen() { tr!("Exit full screen") } else { tr!("Enter full screen") }.into();
        icon(Icon::Fill, if is_big { 27.0 } else { 25.0 }).fg(Tone::WHITE).frame(46.0, 46.0).content_shape(Shape::RECT)
            .press_button(|| MainWindow::shared().toggle_full_screen()).accessibility_label(label.clone()).help(label)
    })
}
