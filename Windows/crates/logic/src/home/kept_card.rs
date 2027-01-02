//! A film or episode the viewer is in the middle of.

use super::HomeKept;
use crate::core::Core;
use crate::library::Keeping;
use pplay_base::tr;

/// What a card of "Continue watching" shows and does. The arrow goes on with it, and everything around the arrow opens its page.
impl HomeKept {
    /// By this the line under the picture knows how far it was when it was last seen.
    /// - `place`: "home" for the row, "card" for the large card.
    pub fn line_id(&self, place: &str) -> String { format!("{place}/{}/{}", self.title.id, self.title.video.as_deref().unwrap_or_default()) }

    /// How far someone is. One that wasn't started keeps the room, so that all names stand on one line.
    pub fn line(&self) -> Option<f64> { self.has_started().then_some(self.title.progress) }

    /// - `is_here`: off without a connection, when it isn't on the device either.
    pub fn spoken_card(&self, is_here: bool) -> String { if is_here { self.spoken() } else { format!("{}, {}", self.spoken(), tr!("not on this device")) } }

    /// The viewer doesn't want to go on with it.
    pub fn unlist(&self, core: &'static Core) { Keeping::shared().unlist(self.title.listed(), core) }
}
