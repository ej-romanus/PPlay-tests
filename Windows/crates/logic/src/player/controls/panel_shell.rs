//! A panel over the film: a card at its right side, or a sheet from below in an upright window. The film stays in sight, because most of what is in panels
//! changes something in it. Its colours are `Theme::on_panel`.

use super::{PanelShape, PlayerLayout};
use pplay_draw::geom::{Insets, Point};

pub struct PanelShell;

impl PanelShell {
    /// Of the upper corners of a sheet.
    pub const SHEET_CORNER: f64 = 28.0;

    /// Around what is in it.
    pub fn insets(layout: &PlayerLayout) -> Insets {
        match layout.panel() {
            PanelShape::Sheet => Insets { top: 28.0, leading: 20.0, bottom: layout.safe.bottom.max(30.0), trailing: 20.0 },
            PanelShape::Card => Insets { top: 20.0, leading: 22.0, bottom: 18.0, trailing: 22.0 },
        }
    }

    /// Where the way out is, from the top and from the right.
    /// - `lowers`: how much lower than a plain title the middle of the first line is. The way out goes along.
    pub fn close_at(layout: &PlayerLayout, lowers: f64) -> (f64, f64) { if layout.panel() == PanelShape::Sheet { (18.0 + lowers, 12.0) } else { (9.0 + lowers, 8.0) } }
}

/// A sheet from below that a finger pulls down by its head to close it. Lists in it scroll as ever.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PulledSheet {
    /// How far down it is.
    pub pull: f64,
    /// Whether this finger pulls, or `None` before that is known.
    pulls: Option<bool>,
    is_closing: bool,
}

impl PulledSheet {
    /// How long it takes back to its place, and how much it bounces.
    pub const BACK: (f64, f64) = (0.3, 0.12);
    /// So far a finger has to go until this looks at it.
    pub const LEAST: f64 = 10.0;

    /// - `start`: where the finger came down, in the sheet where it rests, or that would run away from the finger.
    /// - `way`: how far it has come since.
    /// - `width`: of the sheet.
    pub fn moves(&mut self, start: Point, way: Point, width: f64) {
        // At its head, between the way back and the way out.
        let begins = start.y < 52.0 && start.x > 60.0 && start.x < width - 60.0 && way.y > way.x.abs();
        if *self.pulls.get_or_insert(begins) { self.pull = way.y.max(0.0) }
    }

    /// Whether the panel closes. Otherwise call `is_let_go`.
    /// - `way`, `predicted`: how far down it has come, and would come if it ran out.
    pub fn ends(&mut self, way: f64, predicted: f64) -> bool {
        if self.pulls != Some(true) || !(way > 110.0 || predicted > 260.0) { return false }
        self.is_closing = true;
        true
    }

    /// Nobody holds it any more, also because the system took the finger. Whether it has to go back to its place.
    pub fn is_let_go(&mut self) -> bool {
        self.pulls = None;
        let goes_back = !self.is_closing && self.pull != 0.0;
        if goes_back { self.pull = 0.0 }
        goes_back
    }
}
