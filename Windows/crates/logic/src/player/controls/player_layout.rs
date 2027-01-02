//! The sizes of the player's controls. They follow from the room the player has, not from the device.

use super::PlayerPanel;
use pplay_draw::geom::{Insets, Size, size};

/// A sheet from below in an upright window, and a card at the right side in one that is wider than high. The film stays in sight beside both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelShape { Sheet, Card }

/// What says that the next episode comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutCard { Pill, Box }

impl LayoutCard {
    /// How high it is.
    pub const fn height(self) -> f64 { match self { LayoutCard::Pill => 50.0, LayoutCard::Box => 160.0 } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerLayout {
    /// From edge to edge, with what is under the clock and the home bar.
    pub size: Size,
    /// What the clock, the camera and the home bar take.
    pub safe: Insets,
    /// How high the film's picture is, or 0 while that isn't known or doesn't matter.
    pub picture: f64,
}

/// What lies over the lower edge besides the dock, for `PlayerLayout::covered`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Covers { pub bar: Option<PlayerPanel>, pub tracks: bool, pub card: Option<LayoutCard> }

impl PlayerLayout {
    pub fn new(size: Size, safe: Insets) -> PlayerLayout { PlayerLayout { size, safe, picture: 0.0 } }
    /// Without a clock or a camera.
    pub fn plain(w: f64, h: f64) -> PlayerLayout { PlayerLayout::new(size(w, h), Insets::default()) }

    /// An iPad, or a large window.
    pub fn is_big(&self) -> bool { self.size.w.min(self.size.h) > 700.0 }
    pub fn is_tall(&self) -> bool { self.size.h > self.size.w }
    /// An iPhone held upright, or a window like it.
    pub fn is_compact(&self) -> bool { self.is_tall() && !self.is_big() }
    /// An iPhone on its side, or a low window.
    pub fn is_low(&self) -> bool { !self.is_tall() && !self.is_big() }
    /// Room for words beside the icons.
    pub fn has_words(&self) -> bool { self.size.w > 700.0 }

    /// How many buttons go below the timeline.
    pub fn most_buttons(&self) -> usize { if self.size.w >= 900.0 { 11 } else { 6 } }

    /// From the edge to the controls, also beside a camera.
    pub fn side(&self) -> f64 {
        let edge = self.safe.leading.max(self.safe.trailing);
        if self.is_big() { edge.max(34.0) } else if self.is_tall() { edge.max(14.0) } else { edge.max(16.0) + 4.0 }
    }

    pub fn top(&self) -> f64 {
        let safe = self.safe.top;
        if self.is_tall() { return if self.is_big() { (safe + 10.0).max(34.0) } else { (safe + 5.0).max(16.0) } }
        if self.is_big() { (safe + 6.0).max(30.0) } else { (safe + 4.0).max(16.0) }
    }

    /// Between the dock and the lower edge.
    pub fn dock_gap(&self) -> f64 {
        if self.is_big() { (self.safe.bottom + 6.0).max(26.0) } else if self.is_tall() { self.safe.bottom.max(14.0) } else { 16.0 }
    }
    pub fn dock_height(&self) -> f64 { if self.has_words() { 96.0 } else { 106.0 } }
    /// From the lower edge to the top of the dock.
    pub fn dock_top(&self) -> f64 { self.dock_gap() + self.dock_height() }

    /// From the lower edge to what stands over the film without the controls.
    pub fn alone(&self) -> f64 { (self.safe.bottom + 6.0).max(34.0) }

    /// From the lower edge to the bars that change something in the film.
    pub fn bar_gap(&self) -> f64 {
        if self.is_big() { self.dock_top() + 78.0 } else if self.is_compact() { (self.safe.bottom + 6.0).max(40.0) } else { 20.0 }
    }

    /// How high the sheet with sound and subtitles is. The film keeps the other half, but an iPhone on its side needs most of its height for a few lines.
    pub fn tracks_height(&self) -> f64 {
        if self.is_tall() { return self.tallest_sheet().min(if self.is_big() { 520.0 } else { 720.0 }) }
        (self.size.h * 0.5).max(330.0).min(self.size.h - 24.0).min(460.0)
    }

    /// Beside that sheet there is room for the film and its subtitles. Elsewhere they would stand behind its words.
    pub fn tracks_leave_subtitles(&self) -> bool { !self.is_tall() && self.size.h - self.tracks_height() >= 240.0 }

    /// Between the dock and the row of speeds.
    pub fn speed_gap(&self) -> f64 { if self.is_big() { 78.0 } else if self.is_tall() { 16.0 } else { 10.0 } }

    /// From the lower edge to the top of a bar that subtitles go above, with all the rows it can have.
    fn top_of(&self, bar: PlayerPanel) -> f64 {
        let low = || if self.is_big() { self.dock_top() + 14.0 } else { self.bar_gap() };
        match bar {
            PlayerPanel::Timing => self.bar_gap() + 232.0,
            PlayerPanel::Moment | PlayerPanel::Colours => low() + if self.is_compact() { 310.0 } else { 206.0 },
            // Two rows of its own, and what a button did.
            PlayerPanel::Glow => low() + 180.0,
            // On an iPad on its side they stand below it.
            PlayerPanel::Speed => if self.is_big() && !self.is_tall() { 0.0 } else { self.dock_top() + self.speed_gap() + 62.0 },
            _ => 0.0,
        }
    }

    /// How much of the lower edge the controls lie over, in hundredths of the height. Subtitles go above it.
    pub fn covered(&self, by_dock: bool, others: Covers) -> i64 {
        let mut top = if by_dock { self.dock_top() } else { 0.0 };
        if others.tracks && self.tracks_leave_subtitles() { top = top.max(self.tracks_height()) }
        if let Some(bar) = others.bar { top = top.max(self.top_of(bar)) }
        if let Some(card) = others.card { top = top.max((if by_dock { self.dock_top() + 14.0 } else { self.alone() }) + card.height()) }
        // The upper half is for the film, however small the window is.
        if self.size.h > 0.0 { ((top / self.size.h * 100.0).ceil() as i64).min(60) } else { 0 }
    }

    /// Where the middle of the big buttons is, from the top.
    pub fn middle(&self) -> f64 { self.size.h * if self.is_tall() { 0.5 } else if self.is_big() { 0.49 } else { 0.46 } }
    pub fn play(&self) -> f64 { if self.is_big() { 88.0 } else if self.is_tall() { 70.0 } else { 76.0 } }
    pub fn skip(&self) -> f64 { if self.is_big() { 70.0 } else { 60.0 } }
    /// The buttons beside it stand at 22 and 78 hundredths of the width, under the thumbs.
    pub fn middle_gap(&self) -> f64 { (0.28 * self.size.w.min(1500.0) - (self.play() + self.skip()) / 2.0).max(16.0) }

    /// Where the middle of a skip button is, from the left. The same whether it stands beside the others or by itself.
    /// - `way`: 1 for forward, -1 for back.
    pub fn skip_place(&self, way: i64) -> f64 { self.size.w / 2.0 + way as f64 * ((self.play() + self.skip()) / 2.0 + self.middle_gap()) }

    // Panels

    pub fn panel(&self) -> PanelShape { if self.is_tall() { PanelShape::Sheet } else { PanelShape::Card } }

    /// Somebody writes, and the keyboard takes the lower part.
    fn has_keyboard(&self) -> bool { self.safe.bottom > 100.0 }

    /// - `is_huge`: the words are very large.
    pub fn card_width(&self, is_huge: bool) -> f64 {
        (self.size.w - 2.0 * self.side()).min(if is_huge { 560.0 } else { (self.size.w * 0.36).max(340.0).min(400.0) })
    }

    /// Between the bar at the top and the dock, if that is enough for a panel.
    fn room_between_bars(&self) -> f64 { self.size.h - (self.top() + 56.0) - (self.dock_top() + 10.0) }
    /// In a low window a panel needs the whole height, so the buttons go while it is open.
    pub fn card_leaves_bars(&self) -> bool { self.room_between_bars() >= 360.0 }
    /// Between the card and the lower edge.
    pub fn card_gap(&self) -> f64 { if self.card_leaves_bars() { self.dock_top() + 10.0 } else { self.safe.bottom.max(16.0) } }
    pub fn tallest_card(&self) -> f64 { if self.card_leaves_bars() { self.room_between_bars() } else { self.size.h - self.card_gap() - 16.0 } }

    /// Whether the two parts of a panel stand below each other.
    pub fn stacks_panels(&self) -> bool { self.panel() == PanelShape::Card || self.size.w < 560.0 }

    /// Below the film, which goes up for it. One that is too high for that stays partly behind it, and so does any while somebody writes.
    pub fn tallest_sheet(&self) -> f64 {
        let (whole, below) = (self.size.h - self.safe.top - 20.0, self.size.h - self.safe.top - self.picture - 8.0);
        if self.has_keyboard() { whole } else { whole.min(if below >= 340.0 { below } else { (self.size.h * 0.5).max(390.0) }) }
    }

    /// How far the film goes up while a sheet is open.
    pub fn film_goes_up(&self) -> f64 { if self.is_tall() && self.picture > 0.0 { ((self.size.h - self.picture) / 2.0 - self.safe.top).max(0.0) } else { 0.0 } }
}
