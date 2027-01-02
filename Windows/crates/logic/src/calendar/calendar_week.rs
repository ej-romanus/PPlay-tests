//! The weeks around a month, one at a time. A swipe moves on, also into the next month.

use super::{MonthOfYear, Week, Weeks};
use crate::look::Measures;
use pplay_base::{Calendar, Date};
use pplay_draw::{Size, size};

/// The weeks around a month, one at a time. The page makes it anew for each month.
#[derive(Clone, Debug, PartialEq)]
pub struct WeekPager { calendar: Calendar, pub month: MonthOfYear, pub weeks: Vec<Week> }

impl WeekPager {
    pub fn new(day: Date, calendar: &Calendar) -> WeekPager {
        let month = MonthOfYear::of(day, calendar);
        WeekPager { calendar: calendar.clone(), month, weeks: calendar.weeks_around(month) }
    }

    /// The month that a week stands for.
    pub fn month_of(&self, place: usize) -> MonthOfYear { self.calendar.month_of(&self.weeks[place], self.month) }

    /// Where the chosen day's week is among the others. So it is at the start, and whenever the day changes.
    pub fn place(&self, day: Date) -> Option<usize> {
        let id = self.calendar.week(day).id();
        self.weeks.iter().position(|week| week.id() == id)
    }

    /// The day that is chosen once a swipe shows this week. `None` when nothing changes, or in another month's week, for which it has to rest first.
    pub fn swiped(&self, place: usize, day: Date) -> Option<Date> {
        let week = self.weeks.get(place).filter(|week| week.id() != self.calendar.week(day).id() && self.calendar.month_of(week, self.month) == self.month)?;
        Some(self.calendar.day_like(day, week, self.month))
    }

    /// The day in the other month, whose weeks the first and the last are. Another month brings other weeks, which mustn't happen under a finger, so this is
    /// for when the weeks stand still.
    pub fn rested(&self, place: usize, day: Date) -> Option<Date> {
        let week = self.weeks.get(place)?;
        let other = self.calendar.month_of(week, self.month);
        (other != self.month).then(|| self.calendar.day_like(day, week, other))
    }

    /// The month on screen isn't this day's.
    pub fn is_outside(&self, day: Date, place: usize) -> bool { MonthOfYear::of(day, &self.calendar) != self.month_of(place) }
}

/// The weeks in seven columns, with their episodes in them.
pub struct WeekColumns;

impl WeekColumns {
    pub const GAP: f64 = 8.0;
    /// No column is less high.
    pub const LEAST: f64 = 372.0;

    pub fn side(measures: &Measures) -> f64 { measures.margin() - 8.0 }

    /// Of an episode's picture.
    /// - `width`: the page's.
    pub fn picture(width: f64, measures: &Measures) -> Size {
        let picture = (((width - 2.0 * WeekColumns::side(measures) - 6.0 * WeekColumns::GAP) / 7.0).floor() - 16.0).max(40.0);
        size(picture, (picture * 0.57).round())
    }
}
