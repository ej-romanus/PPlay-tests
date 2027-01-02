//! What comes out from the chosen day on.

use super::{CalendarWords, ComingDay, ComingDays, MonthOfYear, Weeks};
use crate::core::{Coming, Poster, PosterShape};
use crate::shell::TitleRef;
use pplay_base::{Calendar, Date, tr};

/// One below the other. Under each name are its days: one where a day has a list of its own, and more where they share a strip.
#[derive(Clone, Debug, PartialEq)]
pub struct ComingSection {
    pub name: String,
    /// With the name of each, for a strip. The chosen day is there also without episodes.
    pub days: Vec<(String, ComingDay)>,
}

pub struct ComingList;

impl ComingList {
    /// - `is_wide`: the week stands above it with its episodes, so here are only the next ones.
    pub fn sections(day: Date, today: Date, found: &ComingDays, calendar: &Calendar, is_wide: bool) -> Vec<ComingSection> {
        // To the end of the month, and near that a little into the next one.
        let (month, soon) = (MonthOfYear::of(day, calendar), calendar.day(day, 14));
        let month_end = month.moved(1).first(calendar);
        let end = if month_end < soon { soon } else { month_end };
        let named = |one: &ComingDay| (CalendarWords::day(one.date, today, calendar), one.clone());
        if is_wide {
            let week = calendar.week(day);
            let (next, after) = (calendar.day(week.id(), 7), calendar.day(week.id(), 14));
            let name = if week.days.contains(&today) { tr!("Next week") } else { tr!("The week after") };
            let strip = |name: String, days: &[ComingDay]| (!days.is_empty()).then(|| ComingSection { name, days: days.iter().map(named).collect() });
            return [strip(name, found.between(next, after)), if after < end { strip(tr!("Later"), found.between(after, end)) } else { None }].into_iter().flatten().collect()
        }
        if found.between(month.first(calendar), end).is_empty() { return Vec::new() }
        let first = ComingDay { date: day, episodes: found.on(day).to_vec() };
        std::iter::once(&first).chain(found.between(calendar.day(day, 1), end)).map(named).map(|(name, day)| ComingSection { name: name.clone(), days: vec![(name, day)] }).collect()
    }
}

impl Coming {
    pub fn as_ref(&self) -> TitleRef {
        TitleRef {
            r#type: self.r#type.clone(), id: self.title.clone(), name: self.name.clone(), poster: self.poster.clone(), video: Some(self.id.clone()), ..TitleRef::default()
        }
    }

    /// Its series, for the menu that opens where it is held.
    pub fn card(&self) -> Poster {
        Poster { id: self.title.clone(), r#type: self.r#type.clone(), name: self.name.clone(), poster: self.poster.clone(), shape: PosterShape::Poster, ..Poster::default() }
    }
}
