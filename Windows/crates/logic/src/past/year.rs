//! What someone watched in one year.

use super::{KeptYear, PastWords};
use crate::core::WatchedPast;
use crate::letterboxd::{FilmName, LetterboxdDiary};
use crate::shell::TitleRef;
use pplay_base::{Calendar, Date};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct YearTitle {
    pub title: TitleRef,
    /// "2026-12-23"
    pub day: String,
    /// In all, since it was begun.
    pub seconds: f64,
    /// Up to 5, in halves, from Letterboxd. What was said there comes from there each time.
    #[serde(skip)]
    pub rating: Option<f64>,
    /// PPlay doesn't know that it was watched in this year.
    #[serde(skip)]
    pub is_from_diary: bool,
}

impl YearTitle {
    pub fn id(&self) -> String { format!("{}/{}", self.title.r#type, self.title.id) }
    pub fn month(&self) -> i64 { month(&self.day) }
}

fn month(day: &str) -> i64 { day.get(5..7).and_then(|month| month.parse().ok()).unwrap_or_default() }

/// One of the pictures that the year is told in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YearPart { Start, Numbers, Month, Most, Ends, Stars, Wall }

/// What someone watched in one year, as far as the device knows it.
///
/// Stremio only keeps when a title was last watched, and how long in all since it was begun. So a title belongs to the year of its last time, and nothing
/// here says how many hours a year had. Films in the diary from Letterboxd count with the day that is written there.
#[derive(Clone, Debug, PartialEq)]
pub struct Year {
    pub number: i64,
    /// The last ones first.
    titles: Vec<YearTitle>,
}

impl Year {
    /// With fewer there is nothing to tell.
    pub const FEWEST: usize = 5;

    /// What the account dates in this year, the last ones first.
    pub fn titles_of(past: &WatchedPast, year: i64, calendar: &Calendar) -> Vec<YearTitle> {
        past.titles.iter().filter(|entry| ["movie", "series"].contains(&entry.title.r#type.as_str())).filter_map(|entry| {
            let parts = calendar.parts(entry.last?);
            let day = (parts.year == year).then(|| format!("{year:04}-{:02}-{:02}", parts.month, parts.day))?;
            Some(YearTitle { title: TitleRef::from(&entry.title), day, seconds: entry.seconds, ..YearTitle::default() })
        }).collect()
    }

    /// `None` for a year with too little in it.
    /// - `kept`: what was known of the year before some of it was gone on with in the next one.
    pub fn of(past: &WatchedPast, diary: &LetterboxdDiary, year: i64, kept: Vec<YearTitle>, calendar: &Calendar) -> Option<Year> {
        Year::told(past, diary, year, KeptYear { number: year, titles: kept }.with(Year::titles_of(past, year, calendar)).titles)
    }

    /// - `all`: what was ever known of the year, and what the account says of it now.
    pub(super) fn told(past: &WatchedPast, diary: &LetterboxdDiary, year: i64, all: Vec<YearTitle>) -> Option<Year> {
        // Films with the same name can't be told apart, because the library doesn't know their years.
        let mut known: FxHashMap<String, Cow<TitleRef>> = FxHashMap::default();
        let films: Vec<TitleRef> = all.iter().filter(|title| !title.title.is_series()).map(|title| title.title.clone()).collect();
        for film in past.titles.iter().filter(|entry| entry.title.r#type == "movie") {
            known.entry(FilmName::plain(&film.title.name)).or_insert_with(|| Cow::Owned(TitleRef::from(&film.title)));
        }
        for film in &films { known.entry(FilmName::plain(&film.name)).or_insert(Cow::Borrowed(film)); }
        let mut titles: Vec<YearTitle> = {
            let played = all.iter().filter(|title| !title.title.is_series());
            let by_hand = PastWords::by_hand(played.map(|title| (title.title.id.as_str(), title.seconds, title.day.as_str())));
            all.iter().filter(|title| title.title.is_series() || !by_hand.contains(title.title.id.as_str())).cloned().collect()
        };
        let mut places: FxHashMap<String, usize> = FxHashMap::default();
        for (place, title) in titles.iter().enumerate().filter(|(_, title)| !title.title.is_series()) { places.entry(FilmName::plain(&title.title.name)).or_insert(place); }
        let start = format!("{year}-");
        for film in diary.films() {
            let Some(day) = film.watched_on.as_ref().filter(|day| day.len() == 10 && day.starts_with(&start) && (1..=12).contains(&month(day))) else { continue };
            let name = FilmName::plain(&film.name);
            if let Some(place) = places.get(&name) {
                titles[*place].rating = titles[*place].rating.or(film.rating);
            } else {
                // Only one of the diary's films can be it.
                let title = known.remove(&name).map(Cow::into_owned)
                    .unwrap_or_else(|| TitleRef { r#type: "movie".into(), id: format!("letterboxd/{}", film.id()), name: film.name.clone(), ..TitleRef::default() });
                titles.push(YearTitle { title, day: day.clone(), seconds: 0.0, rating: film.rating, is_from_diary: true });
            }
        }
        if titles.len() < Year::FEWEST { return None }
        // On the same day they stay in their order.
        titles.sort_by(|one, other| other.day.cmp(&one.day));
        Some(Year { number: year, titles })
    }

    /// The year to look back on: from the first of December until the end of January.
    pub fn to_show(date: Date, calendar: &Calendar) -> Option<i64> {
        let now = calendar.parts(date);
        match now.month { 12 => Some(now.year), 1 => Some(now.year - 1), _ => None }
    }

    // What there is to tell

    pub fn titles(&self) -> &[YearTitle] { &self.titles }
    pub fn series(&self) -> i64 { self.titles.iter().filter(|title| title.title.is_series()).count() as i64 }
    pub fn films(&self) -> i64 { self.titles.len() as i64 - self.series() }
    pub fn has_diary(&self) -> bool { self.titles.iter().any(|title| title.is_from_diary) }

    /// The month with the most, or the later one of two. `None` when no month has three.
    pub fn fullest(&self) -> Option<(i64, Vec<&YearTitle>)> {
        let mut months: FxHashMap<i64, usize> = FxHashMap::default();
        for title in &self.titles { *months.entry(title.month()).or_default() += 1 }
        let (month, _) = months.into_iter().max_by_key(|(month, count)| (*count, *month)).filter(|(_, count)| *count >= 3)?;
        Some((month, self.titles.iter().filter(|title| title.month() == month).collect()))
    }

    /// The three that took most of the time. Less isn't a list.
    pub fn most(&self) -> Vec<&YearTitle> {
        let mut found: Vec<&YearTitle> = self.titles.iter().filter(|title| title.seconds >= 60.0).collect();
        if found.len() < 3 { return Vec::new() }
        found.sort_by(|one, other| other.seconds.total_cmp(&one.seconds));
        found.truncate(3);
        found
    }

    /// The first film and the last title. A series that went on for months only has its last day here, so it can't be the first.
    pub fn ends(&self) -> Option<(&YearTitle, &YearTitle)> {
        let (first, last) = (self.titles.iter().rfind(|title| !title.title.is_series())?, self.titles.first()?);
        (first.id() != last.id() && first.day != last.day).then_some((first, last))
    }

    /// The film with the most stars, and the last one of several.
    pub fn starred(&self) -> Option<&YearTitle> {
        let most = self.titles.iter().filter_map(|title| title.rating).max_by(f64::total_cmp).filter(|most| *most > 0.0)?;
        self.titles.iter().find(|title| title.rating == Some(most))
    }

    pub fn parts(&self) -> Vec<YearPart> {
        let has = |is_there: bool, part: YearPart| is_there.then_some(part);
        [Some(YearPart::Start), Some(YearPart::Numbers), has(self.fullest().is_some(), YearPart::Month), has(!self.most().is_empty(), YearPart::Most),
         has(self.ends().is_some(), YearPart::Ends), has(self.starred().is_some(), YearPart::Stars), Some(YearPart::Wall)].into_iter().flatten().collect()
    }

    /// The title that gives a page its colour.
    pub fn first(&self, part: YearPart) -> Option<&YearTitle> {
        match part {
            YearPart::Start | YearPart::Wall => self.titles.first(),
            // Another one than on the page before.
            YearPart::Numbers => self.titles.get(1),
            YearPart::Month => self.fullest().and_then(|(_, titles)| titles.first().copied()),
            YearPart::Most => self.most().first().copied(),
            YearPart::Ends => self.ends().map(|(first, _)| first),
            YearPart::Stars => self.starred(),
        }
    }
}

