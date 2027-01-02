//! The app's own window.

use std::cell::{Cell, RefCell};

use pplay_window::{System, Window};
use serde::{Deserialize, Serialize};

use crate::prelude::*;

/// The app's own window, for what the views can't do with it.
pub struct MainWindow {
    window: RefCell<Option<Window>>,
    fills_screen: Signal<bool>,
    is_maximized: Signal<bool>,
    is_focused: Signal<bool>,
    /// It is on the screen, neither minimised nor covered by everything.
    is_seen: Signal<bool>,
    /// What the viewer has set for all apps.
    system: Signal<System>,
    /// Neither a film nor a sheet is over the pages.
    pub has_sheet: Signal<bool>,
    /// It was closed while something goes on that may not end with it.
    is_closed: Cell<bool>,
}

pplay_base::shared!(MainWindow);

/// Where it was, for the next time.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct KeptPlace { x: f64, y: f64, width: f64, height: f64, is_maximized: bool }

impl MainWindow {
    pub const LEAST: Size = size(800.0, 500.0);
    pub const USUAL: Size = size(1280.0, 800.0);
    const PLACE: &str = "WindowPlace";

    fn new() -> MainWindow {
        MainWindow {
            window: RefCell::default(), fills_screen: Signal::new(false), is_maximized: Signal::new(false), is_focused: Signal::new(true), is_seen: Signal::new(true),
            system: Signal::new(System::default()), has_sheet: Signal::new(false), is_closed: Cell::new(false),
        }
    }

    pub fn window(&self) -> Option<Window> { self.window.borrow().clone() }
    pub fn fills_screen(&self) -> bool { self.fills_screen.get() }
    pub fn is_maximized(&self) -> bool { self.is_maximized.get() }
    /// The viewer writes and presses keys here.
    pub fn is_focused(&self) -> bool { self.is_focused.get() }
    /// What `scenePhase == .active` is in the Swift app.
    pub fn is_seen(&self) -> bool { self.is_seen.get() }
    pub fn system(&self) -> System { self.system.get() }

    /// Brings it to the front, from wherever it is.
    pub fn show(&self) {
        self.is_closed.set(false);
        if let Some(window) = self.window() { window.show(); window.bring_to_front() }
    }

    pub fn toggle_full_screen(&self) { if let Some(window) = self.window() { let fills = window.fills_screen(); window.fill_screen(!fills); self.look(&window) } }
    /// Gives the window the film's shape, so that nothing black is left around it.
    pub fn fit(&self, shape: f64) { if let Some(window) = self.window().filter(|_| !self.fills_screen.peek() && pplay_window::place::can_fit(shape)) { window.fit(shape) } }

    /// Neither a film nor a sheet is over the pages.
    pub fn shows_pages(&self) -> bool { !Stage::shared().covers() && !self.has_sheet.get() && !Places::shared().adds_addon.get() }
    pub fn can_go_back(&self) -> bool { let places = Places::shared(); self.shows_pages() && !places.is_at_start(places.current()) }

    // What its host tells.

    pub(super) fn found(&self, window: &Window) { *self.window.borrow_mut() = Some(window.clone()); self.look(window); self.system.set(pplay_window::system()) }
    pub(super) fn look(&self, window: &Window) {
        if self.fills_screen.peek() != window.fills_screen() { self.fills_screen.set(window.fills_screen()) }
        if self.is_maximized.peek() != window.is_maximized() { self.is_maximized.set(window.is_maximized()) }
    }
    pub(super) fn focus(&self, is: bool) { self.is_focused.set(is) }
    pub(super) fn hide(&self, is: bool) { self.is_seen.set(!is) }
    pub(super) fn ask_system(&self) { let now = pplay_window::system(); if self.system.peek() != now { self.system.set(now) } }

    /// Where it was the last time.
    pub(super) fn kept_place() -> Option<(Rect, bool)> {
        let kept: KeptPlace = Settings::json(MainWindow::PLACE)?;
        Some((rect(kept.x, kept.y, kept.width, kept.height), kept.is_maximized)).filter(|(area, _)| area.w > 100.0 && area.h > 100.0)
    }
    pub(super) fn keep_place(&self) {
        let Some(window) = self.window() else { return };
        let place = window.place();
        let now = KeptPlace { x: place.rect.x, y: place.rect.y, width: place.rect.w, height: place.rect.h, is_maximized: place.is_maximized };
        if Settings::json::<KeptPlace>(MainWindow::PLACE) != Some(now) { Settings::set_json(MainWindow::PLACE, &now) }
    }
}
