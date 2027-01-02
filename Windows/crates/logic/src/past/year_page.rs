//! A year in a few pictures, that one goes through with a swipe, a tap or the arrow keys.

use super::{Year, YearPart, Years};
use crate::core::Core;
use pplay_base::{Date, Signal};
use pplay_draw::{Size, size};
use rustc_hash::FxHashSet;
use std::sync::Arc;

#[cfg(debug_assertions)]
thread_local! { static SHOWCASE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) }; }

/// A year in a few pictures, that one goes through with a swipe, a tap or the arrow keys. Nothing goes on by itself.
pub struct YearPage {
    number: i64,
    year: Signal<Option<Arc<Year>>>,
    has_looked: Signal<bool>,
    shown: Signal<YearPart>,
    /// Pages that have come to rest once. Their words are there from then on.
    arrived: Signal<FxHashSet<YearPart>>,
}

impl YearPage {
    pub fn new(number: i64) -> YearPage {
        YearPage { number, year: Signal::default(), has_looked: Signal::default(), shown: Signal::new(YearPart::Start), arrived: Signal::default() }
    }

    /// The page to go to, to look at it.
    #[cfg(debug_assertions)]
    pub fn show_at_once(place: Option<usize>) { SHOWCASE.set(place) }

    pub fn year(&self) -> Option<Arc<Year>> { self.year.get() }
    /// There is nothing to tell of it.
    pub fn is_empty(&self) -> bool { self.has_looked.get() && self.year.with(Option::is_none) }
    pub fn part(&self) -> YearPart { self.shown.get() }
    /// A swipe came to this one.
    pub fn show(&self, part: YearPart) { self.shown.set(part) }

    /// Once the page is on screen and the core is ready.
    pub async fn read(&self, core: &Core) {
        if self.year.peek_with(Option::is_some) { return }
        let Some(past) = core.past().await else { return };
        let year = Years::shared().year(self.number, Arc::new(past), &core.account.peek(), Date::now()).await;
        self.year.set(year);
        self.has_looked.set(true);
        #[cfg(debug_assertions)]
        if let Some(part) = SHOWCASE.get().and_then(|place| self.year.peek()?.parts().get(place).copied()) {
            pplay_base::exec::seconds(1.0).await;
            self.shown.set(part);
        }
    }

    /// Where the page stands among the others, and how many there are.
    pub fn place(&self) -> Option<(usize, usize)> {
        let parts = self.year.with(|year| year.as_ref().map(|year| year.parts()))?;
        Some((parts.iter().position(|part| *part == self.part())?, parts.len()))
    }

    /// True if there is a page that far on.
    pub fn go(&self, steps: isize) -> bool {
        let (Some(parts), now) = (self.year.peek_with(|year| year.as_ref().map(|year| year.parts())), self.shown.peek()) else { return false };
        let next = parts.iter().position(|part| *part == now).and_then(|place| place.checked_add_signed(steps)).and_then(|place| parts.get(place));
        if let Some(next) = next { self.shown.set(*next) }
        next.is_some()
    }

    /// A tap at the left third of the page goes back.
    pub fn tap(&self, x: f64, width: f64) -> bool { self.go(if x < width / 3.0 { -1 } else { 1 }) }

    /// Its words come up now. The page calls it 200 ms after this one came to rest.
    pub fn arrive(&self, part: YearPart) { if !self.arrived.peek_with(|arrived| arrived.contains(&part)) { self.arrived.update(|arrived| arrived.insert(part)); } }
    pub fn is_there(&self, part: YearPart) -> bool { self.arrived.with(|arrived| arrived.contains(&part)) }

    /// Its posters are only fetched when it is next.
    pub fn is_near(&self, part: YearPart) -> bool {
        if self.is_there(part) { return true }
        let Some(parts) = self.year.with(|year| year.as_ref().map(|year| year.parts())) else { return false };
        let (now, place) = (self.part(), |part: YearPart| parts.iter().position(|one| *one == part).unwrap_or_default());
        place(part).abs_diff(place(now)) <= 1
    }
}

/// How large everything is on a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YearRoom { pub room: Size, pub has_wide_hero: bool }

impl YearRoom {
    pub fn width(&self) -> f64 { self.room.w - 48.0 }
    pub fn is_wide(&self) -> bool { self.room.w > 700.0 }
    /// Pictures and words stand beside each other.
    pub fn is_across(&self) -> bool { self.is_wide() && self.has_wide_hero }
    /// Of the lettering, which is made for an upright phone.
    pub fn part(&self) -> f64 { (self.room.h / 600.0).max(0.45).min(if self.is_wide() { 1.6 } else { 1.2 }) }
    fn poster(width: f64) -> Size { size(width.floor(), (width.floor() * 1.5).round()) }

    /// Each of the three in the fan of the fullest month. Open and across it is a little wider than two of them: 2.3.
    pub fn in_fan(&self) -> Size {
        YearRoom::poster(if self.is_across() { (self.width() * 0.24).min(self.room.h / 3.0) } else { (self.width() * 0.44).min(self.room.h * 0.28) })
    }

    /// Of those that took most of the time.
    /// - `place`: the first one is larger.
    pub fn of_most(&self, place: usize) -> Size {
        let large = ((self.width() - 24.0) * 0.46).min(self.room.h * 0.34);
        YearRoom::poster(if place == 0 { large } else { large * 0.58 })
    }

    /// Of the first and the last one.
    pub fn of_ends(&self) -> Size { YearRoom::poster(((self.width() - 16.0) / 2.0).min(self.room.h * 0.36)) }

    /// Of the one with the most stars.
    pub fn of_stars(&self) -> Size {
        YearRoom::poster(if self.is_across() { (self.width() * 0.36).min(self.room.h * 0.4) } else { (self.width() * 0.6).min(self.room.h * 0.33) })
    }
}
