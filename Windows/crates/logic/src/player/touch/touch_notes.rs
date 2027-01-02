//! The sizes and words of what the screen says while fingers and keys do something with the film.

use crate::player::controls::PlayerLayout;
use crate::player::preview::PreviewPicture;
use crate::player::Clock;
use pplay_base::tr;

/// The stream stalls, or is too slow, so there is another one to go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble { Stalls, Slow }

impl Trouble {
    pub fn words(self) -> String { if self == Trouble::Slow { tr!("This source is too slow") } else { tr!("This source keeps stalling") } }
    pub fn offer(self) -> String { if self == Trouble::Slow { tr!("Try a smaller one") } else { tr!("Try another one") } }
}

pub struct TouchNotes;

impl TouchNotes {
    /// Double speed while a finger holds, or for good.
    pub fn fast(stays: bool) -> String { if stays { tr!("2× stays on") } else { tr!("2×. Slide up to keep it") } }

    /// How wide the picture over the words is, where letting go takes the film. `None` where it would be too small to tell anything, on a very low screen.
    /// - `shape`: how wide the film is for its height.
    pub fn picture_width(layout: &PlayerLayout, shape: f64) -> Option<f64> {
        let usual = if layout.is_big() { 268.0 } else { 208.0 };
        let high = PreviewPicture::height(usual, shape);
        // Half the words, the gap, and the edge of the screen.
        let room = layout.middle() - 48.0 - 10.0 - layout.safe.top.max(12.0);
        let width = usual.min(usual * room / high);
        (width >= 120.0).then_some(width)
    }

    /// The line under the time that letting go leads to.
    pub fn way(from: f64, to: f64) -> String {
        if from == to { tr!("Let go here to stay") } else { format!("{}{}", if to > from { "+" } else { "−" }, Clock::text((to - from).abs())) }
    }

    /// Of the bar for brightness or volume.
    pub fn meter_height(layout: &PlayerLayout) -> f64 { (layout.size.h * 0.45).min(176.0) }

    pub fn return_words(place: f64) -> String { tr!("Return to %@", Clock::text(place)) }
    /// - `episode`: its number, or its name without one.
    pub fn way_back(episode: &str) -> String { tr!("Back to %@", episode) }

    /// From the lower edge to the buttons that stand on the film by themselves.
    pub fn foot(layout: &PlayerLayout, shows_controls: bool) -> f64 { if shows_controls { layout.dock_top() + 14.0 } else { layout.alone() } }
    /// The same for the button that unlocks the screen.
    pub fn unlock_foot(layout: &PlayerLayout) -> f64 { (layout.safe.bottom + 10.0).max(if layout.is_big() { 60.0 } else { 30.0 }) }
    /// Seconds to hold it.
    pub const PATIENCE: f64 = 0.7;
    /// How far a finger may move meanwhile.
    pub const SLACK: f64 = 60.0;
}
