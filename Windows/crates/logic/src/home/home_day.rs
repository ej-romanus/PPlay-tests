//! Which day it is for Home.

use pplay_base::{Calendar, Date};

/// Which day it is for Home. A new one begins at four in the morning where the viewer is, so that nobody who is still up gets another Home.
pub struct HomeDay;

impl HomeDay {
    /// As "2026-12-26".
    pub fn now() -> String { HomeDay::of(Date::now(), &Calendar::viewers()) }

    pub fn of(date: Date, calendar: &Calendar) -> String { (date - 4.0 * 3600.0).iso_day_in(calendar) }
}
