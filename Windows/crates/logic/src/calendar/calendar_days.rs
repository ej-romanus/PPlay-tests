//! Months and weeks as the viewer counts them, and what comes out on each day.

use crate::core::{CalendarMonth, Coming};
use pplay_base::{Calendar, Date};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A month as the core counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MonthOfYear { pub year: i64, pub month: i64 }

impl MonthOfYear {
    pub const fn new(year: i64, month: i64) -> MonthOfYear { MonthOfYear { year, month } }

    pub fn of(day: Date, calendar: &Calendar) -> MonthOfYear {
        let parts = calendar.parts(day);
        MonthOfYear { year: parts.year, month: parts.month }
    }

    pub fn moved(self, months: i64) -> MonthOfYear {
        let count = self.year * 12 + self.month - 1 + months;
        MonthOfYear { year: count.div_euclid(12), month: count.rem_euclid(12) + 1 }
    }

    pub fn first(self, calendar: &Calendar) -> Date {
        // At noon, because in some places a clock change leaves out midnight.
        calendar.start_of_day(calendar.date(self.year, self.month, 1, 12, 0, 0).unwrap_or_default())
    }
}

impl From<&CalendarMonth> for MonthOfYear { fn from(month: &CalendarMonth) -> MonthOfYear { MonthOfYear { year: month.year, month: month.month } } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Week {
    /// Each at its start.
    pub days: [Date; 7],
}

impl Week {
    /// Its first day.
    pub fn id(&self) -> Date { self.days[0] }
}

/// The weeks of the viewer's calendar.
pub trait Weeks {
    fn week(&self, day: Date) -> Week;
    /// Whole weeks, so the first and the last can have days of other months.
    fn weeks(&self, month: MonthOfYear) -> Vec<Week>;
    /// The weeks of a month with one more on each side. Those two lie wholly in other months.
    fn weeks_around(&self, month: MonthOfYear) -> Vec<Week>;
    /// The month whose week this is, when it stands beside those of `month`.
    fn month_of(&self, week: &Week, month: MonthOfYear) -> MonthOfYear;
    /// The same weekday of another week, or the nearest one that is still in the month.
    fn day_like(&self, day: Date, week: &Week, month: MonthOfYear) -> Date;
}

/// How far into the viewer's week a day is.
fn place(calendar: &Calendar, day: Date) -> i64 { (calendar.weekday(day) - calendar.first_weekday + 7) % 7 }

impl Weeks for Calendar {
    fn week(&self, day: Date) -> Week {
        let first = self.day(day, -place(self, day));
        Week { days: std::array::from_fn(|days| self.day(first, days as i64)) }
    }

    fn weeks(&self, month: MonthOfYear) -> Vec<Week> {
        let (mut next, end) = (self.week(month.first(self)), month.moved(1).first(self));
        let mut weeks = Vec::with_capacity(8);
        loop {
            weeks.push(next);
            let first = self.day(next.id(), 7);
            if first >= end { return weeks }
            next = self.week(first);
        }
    }

    fn weeks_around(&self, month: MonthOfYear) -> Vec<Week> {
        let mut weeks = self.weeks(month);
        let (Some(first), Some(last)) = (weeks.first().map(Week::id), weeks.last().map(Week::id)) else { return weeks };
        weeks.insert(0, self.week(self.day(first, -7)));
        weeks.push(self.week(self.day(last, 7)));
        weeks
    }

    fn month_of(&self, week: &Week, month: MonthOfYear) -> MonthOfYear {
        let [first, .., last] = week.days;
        if last < month.first(self) { return MonthOfYear::of(last, self) }
        if first < month.moved(1).first(self) { month } else { MonthOfYear::of(first, self) }
    }

    fn day_like(&self, day: Date, week: &Week, month: MonthOfYear) -> Date {
        let same = week.days[place(self, day) as usize];
        if MonthOfYear::of(same, self) == month { return same }
        let mut others = week.days.iter().copied().filter(|day| MonthOfYear::of(*day, self) == month);
        (if same < month.first(self) { others.next() } else { others.next_back() }).unwrap_or(same)
    }
}

/// What comes out of one series on one day.
#[derive(Clone, Debug, PartialEq)]
pub struct ComingGroup { pub first: Coming, pub others: Vec<Coming> }

impl ComingGroup {
    pub fn id(&self) -> &str { &self.first.id }
    pub fn count(&self) -> usize { self.others.len() + 1 }

    /// Each series once, where its first episode stands.
    pub fn all(episodes: &[Coming]) -> Vec<ComingGroup> {
        let mut groups: Vec<ComingGroup> = Vec::new();
        for episode in episodes {
            if let Some(group) = groups.iter_mut().find(|group| group.first.title == episode.title) { group.others.push(episode.clone()) }
                else { groups.push(ComingGroup { first: episode.clone(), others: Vec::new() }) }
        }
        groups
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComingDay { pub date: Date, pub episodes: Vec<Coming> }

/// What comes out on each of the viewer's own days. A copy costs nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComingDays {
    /// Those with episodes, in order.
    days: Arc<Vec<ComingDay>>,
}

impl ComingDays {
    /// The core sends a day more on both sides of a month, because it doesn't know the viewer's time zone. Those days aren't whole, so they are left out.
    pub fn new<'a>(months: impl IntoIterator<Item = &'a CalendarMonth>, calendar: &Calendar) -> ComingDays {
        let mut found: BTreeMap<(i64, i64, i64), Vec<&Coming>> = BTreeMap::new();
        for month in months {
            for episode in &month.episodes {
                let parts = calendar.parts(episode.released);
                if (parts.year, parts.month) == (month.year, month.month) { found.entry((parts.year, parts.month, parts.day)).or_default().push(episode) }
            }
        }
        let days = found.into_values().map(|mut episodes| {
            episodes.sort_by(|one, other| one.released.since_1970().total_cmp(&other.released.since_1970()));
            ComingDay { date: calendar.start_of_day(episodes[0].released), episodes: episodes.into_iter().cloned().collect() }
        }).collect();
        ComingDays { days: Arc::new(days) }
    }

    pub fn days(&self) -> &[ComingDay] { &self.days }
    pub fn groups(&self, day: Date) -> Vec<ComingGroup> { ComingGroup::all(self.on(day)) }
    pub fn on(&self, day: Date) -> &[Coming] { self.days.iter().find(|one| one.date == day).map_or(&[], |one| &one.episodes) }

    /// From the first one up to the second, without that one.
    pub fn between(&self, start: Date, end: Date) -> &[ComingDay] {
        let from = self.days.partition_point(|day| day.date < start);
        let to = self.days.partition_point(|day| day.date < end);
        &self.days[from..to.max(from)]
    }
}

/// The months by what they are, the first of two with the same.
pub(super) fn by_month(months: Vec<CalendarMonth>) -> FxHashMap<MonthOfYear, Arc<CalendarMonth>> {
    let mut all = FxHashMap::default();
    for month in months { all.entry(MonthOfYear::from(&month)).or_insert_with(|| Arc::new(month)); }
    all
}
