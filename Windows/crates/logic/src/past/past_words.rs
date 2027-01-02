//! How the page of what someone has watched puts numbers and months into words.

use crate::core::{PastEntry, WatchedPast, Words};
use crate::home::HomeWords;
use pplay_base::dates::{Calendar, Style, number};
use pplay_base::{InWords, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::hash::Hash;

pub struct PastWords;

/// A number, and what it counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure { pub value: i64, pub name: String }

impl Figure {
    fn of(value: i64, name: String) -> Option<Figure> { (value > 0).then_some(Figure { value, name }) }
    pub fn number(&self) -> String { number(self.value) }
}

/// The months of the list, each with what was last watched in it.
#[derive(Clone, Debug, PartialEq)]
pub struct PastMonth {
    /// "2026-12", empty for what has no date, or "by hand".
    pub id: String,
    pub name: String,
    pub titles: Vec<PastEntry>,
}

impl PastWords {
    /// The time first. A nought says nothing, so it isn't there.
    pub fn figures(past: &WatchedPast) -> Vec<Figure> {
        let minutes = (past.seconds / 60.0) as i64;
        let hours = minutes / 60;
        let time = if hours > 0 { Figure::of(hours, tr!("hours, for %lld", count = hours)) } else { Figure::of(minutes, tr!("minutes, for %lld", count = minutes)) };
        time.into_iter().chain(PastWords::figures_of(past.films, past.series)).collect()
    }

    pub fn figures_of(films: i64, series: i64) -> Vec<Figure> {
        [Figure::of(films, tr!("films, for %lld", count = films)), Figure::of(series, tr!("series, for %lld", count = series))].into_iter().flatten().collect()
    }

    /// As many days as the hours are, once that is worth saying: "That is 8 days and 20 hours."
    pub fn days(seconds: f64) -> Option<String> {
        let hours = (seconds / 3600.0) as i64;
        let (days, rest) = (hours / 24, hours % 24);
        if days <= 0 { return None }
        let parts: Vec<String> = [Some(tr!("%lld days", count = days)), (rest > 0).then(|| tr!("%lld hours", count = rest))].into_iter().flatten().collect();
        Some(tr!("That is %@.", Words::list(&parts)))
    }

    /// Below a poster: "31 h" or "48 min".
    pub fn time(seconds: f64) -> Option<String> {
        let minutes = (seconds / 60.0).round() as i64;
        if minutes <= 0 { return None }
        Some(if minutes >= 600 { tr!("%@ h", number(minutes / 60)) } else { HomeWords::length(minutes) })
    }

    /// The list comes in order, so the months do too. Films that were marked by hand by the handful say nothing about a month, so they come together at the
    /// end.
    pub fn months(titles: &[PastEntry], calendar: &Calendar) -> Vec<PastMonth> {
        let days: Vec<Option<(i64, i64, i64)>> = titles.iter().map(|title| title.last.map(|last| {
            let parts = calendar.parts(last);
            (parts.year, parts.month, parts.day)
        })).collect();
        let films = titles.iter().zip(&days).filter(|(title, _)| title.title.r#type == "movie");
        let by_hand = PastWords::by_hand(films.filter_map(|(title, day)| Some((title.title.id.as_str(), title.seconds, (*day)?))));
        let (mut months, mut marked): (Vec<PastMonth>, Vec<PastEntry>) = Default::default();
        for (title, day) in titles.iter().zip(days) {
            if title.title.r#type == "movie" && by_hand.contains(title.title.id.as_str()) { marked.push(title.clone()); continue }
            let id = day.map(|(year, month, _)| format!("{year}-{month}")).unwrap_or_default();
            if let Some(month) = months.last_mut().filter(|month| month.id == id) { month.titles.push(title.clone()); continue }
            let name = title.last.map_or_else(|| tr!("Some time ago"), |last| last.formatted_in(Style::Month, calendar).as_heading());
            months.push(PastMonth { id, name, titles: vec![title.clone()] });
        }
        if !marked.is_empty() { months.push(PastMonth { id: "by hand".into(), name: tr!("Marked by hand"), titles: marked }) }
        months
    }

    /// The films that were marked as watched by the handful: so many on one day, and none of them played. Their day is only that of the marking. One or two
    /// may well have been seen at the cinema that evening.
    /// - `films`: their ids, for how long they were played, and their day.
    pub fn by_hand<'a, Day: Hash + Eq>(films: impl Iterator<Item = (&'a str, f64, Day)>) -> FxHashSet<&'a str> {
        let mut days: FxHashMap<Day, Vec<&str>> = FxHashMap::default();
        for (id, seconds, day) in films { if seconds < 60.0 { days.entry(day).or_default().push(id) } }
        days.into_values().filter(|films| films.len() > 3).flatten().collect()
    }
}
