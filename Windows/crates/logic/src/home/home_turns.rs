//! The large cards at the top of Home that a finger turns to.

use pplay_base::tr;
use std::time::Duration;

/// Which of the large cards one is at. The first one has a name of its own, because its title can become another one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HomeTurn {
    /// The names of all of them, in order.
    pub names: Vec<String>,
    /// `None` before anyone turned.
    pub current: Option<String>,
}

impl HomeTurn {
    pub const FIRST: &'static str = "first";
    /// Someone who comes back after this long starts with the first one again.
    pub const LONG: Duration = Duration::from_secs(600);
    /// Everything that belongs to opening the app comes before the others.
    pub const SETTLES: Duration = Duration::from_millis(900);
    /// The place changes halfway, and the page's colour once the card is about there.
    pub const RESTS: Duration = Duration::from_millis(220);

    /// - `others`: the ids of the titles beside the first.
    pub fn new<'a>(others: impl IntoIterator<Item = &'a str>, current: Option<String>) -> HomeTurn {
        HomeTurn { names: std::iter::once(HomeTurn::FIRST).chain(others).map(str::to_owned).collect(), current }
    }

    /// The place of the current one. One that is gone counts as the first.
    pub fn place(&self) -> usize { self.current.as_ref().and_then(|current| self.names.iter().position(|name| name == current)).unwrap_or(0) }

    /// The one so many further. It stays where there are no more.
    pub fn next(&self, steps: isize) -> &str {
        let place = self.place().saturating_add_signed(steps).min(self.names.len().saturating_sub(1));
        self.names.get(place).map_or(HomeTurn::FIRST, String::as_str)
    }

    /// How many cards are made: those that were in sight, and the next one. The rest is only made when someone gets near it.
    pub fn made(&self, before: usize) -> usize { before.max(self.place() + 2) }

    /// "2 of 3", for the screen reader.
    pub fn spoken(&self) -> String { tr!("%@ of %@", self.place() + 1, self.names.len()) }

    /// While a row of cards turns, the words on a card move a little further than the card, so that its picture seems to lie behind them.
    /// They only go past the card's edge on the side that is out of sight.
    /// - `moved`: how far the card is from its place at rest, and `width` how far it is to the next card.
    pub fn goes_ahead(moved: f64, width: f64) -> f64 { 24.0 * (moved / width.max(1.0)).clamp(-1.0, 1.0) }
}
