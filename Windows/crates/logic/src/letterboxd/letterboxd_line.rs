//! What the viewer thought of a film on Letterboxd, in words, and the page with all of their films.

use super::{Letterboxd, LetterboxdFeed, LetterboxdFilm};
use crate::library::{LibraryFilter, SearchNames};
use pplay_base::dates::{Style, number};
use pplay_base::{Calendar, Date, Signal, blocking, tr};
use std::sync::Arc;

pub struct LetterboxdWords;

#[derive(Clone, Debug, PartialEq)]
pub struct AboutFilm {
    pub main: String,
    pub below: String,
    /// Stars are read out one by one.
    pub spoken: String,
}

impl LetterboxdWords {
    pub fn line(film: Option<&LetterboxdFilm>) -> AboutFilm {
        let Some(film) = film else { return AboutFilm { main: tr!("Rate or review"), below: tr!("On Letterboxd"), spoken: tr!("rate or review") } };
        let day = film.watched_on.as_deref().and_then(LetterboxdWords::day);
        let watched = day.as_ref().map(|day| tr!("watched %@", day));
        let Some(rating) = film.rating else {
            return AboutFilm {
                main: tr!("Rate or review"), below: day.map_or_else(|| tr!("You watched it"), |day| tr!("Watched %@", day)),
                spoken: tr!("%@, rate or review", watched.unwrap_or_else(|| tr!("watched"))),
            };
        };
        let with = |first: String| match &watched { Some(watched) => format!("{first}, {watched}"), None => first };
        AboutFilm { main: LetterboxdFilm::stars(rating), below: with(tr!("Your rating")), spoken: with(tr!("your rating is %@ out of 5", number(rating))) }
    }

    /// "2026-12-23" becomes "23 December 2026", as the device writes it.
    pub fn day(text: &str) -> Option<String> {
        let date = Date::from_iso(text).filter(|_| LetterboxdFeed::is_day(text))?;
        Some(date.formatted_in(Style::DayAndYear, &Calendar::new("UTC", 1)))
    }

    pub fn films(brought_in: Option<Date>) -> String {
        let news = match brought_in {
            Some(day) => tr!("All your films came in on %@. New entries come from your public diary. What you only rate or mark as watched there comes when you bring in all your films again.", day.formatted(Style::DayAndYear)),
            None => tr!("PPlay reads the newest entries of your public diary now and then. To have everything you ever watched and rated, bring in all your films once."),
        };
        news + " " + &tr!("Films from Letterboxd count as seen in suggestions, but aren’t marked as watched in your account. To suggest similar ones, PPlay looks up the films you rated highly by name in a public list.")
    }
}

/// Everything the viewer has watched, as Letterboxd knows it.
#[derive(Default)]
pub struct LetterboxdFilmsPage {
    pub text: Signal<String>,
    films: Signal<Arc<Vec<LetterboxdFilm>>>,
    names: Signal<Arc<SearchNames>>,
}

impl LetterboxdFilmsPage {
    /// Asked for again whenever the films are others.
    pub async fn read(&self, letterboxd: &Letterboxd) {
        let all = pplay_base::untracked(|| letterboxd.films());
        let films: Arc<Vec<LetterboxdFilm>> = blocking(move || Arc::new(all.diary.newest_first().into_iter().cloned().collect())).await;
        self.films.put(films.clone());
        let names = LibraryFilter::names(films.iter().map(|film| film.name.clone()).collect(), self.names.peek()).await;
        self.names.put(Arc::new(names));
    }

    pub fn has_films(&self) -> bool { self.films.with(|films| !films.is_empty()) }
    pub fn films(&self) -> Arc<Vec<LetterboxdFilm>> { self.films.get() }

    /// Where those stand among `films` that have the words in their name.
    pub fn shown(&self) -> Vec<usize> {
        let films = self.films.get();
        let named: Vec<(usize, &str)> = films.iter().enumerate().map(|(place, film)| (place, film.name.as_str())).collect();
        let found = self.text.with(|text| self.names.with(|names| LibraryFilter::fitting(named, text, names, |(_, name)| name)));
        found.into_iter().map(|(place, _)| place).collect()
    }

    /// Below the name: the year and the day.
    pub fn facts(film: &LetterboxdFilm) -> String {
        let day = film.watched_on.as_deref().and_then(LetterboxdWords::day);
        [film.year.map(|year| year.to_string()), day.map(|day| tr!("watched %@", day))].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    /// How the stars are read out.
    pub fn spoken(rating: f64) -> String { tr!("%@ out of 5", number(rating)) }
}
