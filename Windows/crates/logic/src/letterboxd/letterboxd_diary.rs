//! What the viewer has watched, as Letterboxd knows it.

use super::{FilmName, FilmYears};
use pplay_base::Date;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// A film that the viewer has watched, as Letterboxd knows it. Its number at IMDb isn't among what Letterboxd tells.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LetterboxdFilm {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// Up to 5, in halves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    /// Days are written as "2026-12-23".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rated_on: Option<String>,
    /// The rating is from a list of all of them or from the film's page, so an entry of the diary from that day doesn't count more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_rating_sure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watched_on: Option<String>,
    pub is_liked: bool,
    pub is_reviewed: bool,
}

impl LetterboxdFilm {
    pub fn new(name: &str, year: Option<i64>) -> LetterboxdFilm { LetterboxdFilm { name: name.to_owned(), year, ..LetterboxdFilm::default() } }

    pub fn id(&self) -> String { LetterboxdFilm::id_of(&self.name, self.year) }

    pub fn id_of(name: &str, year: Option<i64>) -> String { format!("{}/{}", FilmName::plain(name), year.unwrap_or(0)) }

    /// The one of that year among films with the same name, or else one from the year before or after.
    pub fn best<One: Copy>(same: &[One], year: Option<i64>, of: impl Fn(One) -> Option<i64>) -> Option<One> {
        same.iter().copied().find(|one| of(*one) == year).or_else(|| same.iter().copied().find(|one| FilmYears::fit(of(*one), year)))
    }

    /// "★★★½"
    pub fn stars(rating: f64) -> String {
        let halves = (rating * 2.0).round().max(0.0) as usize;
        "★".repeat(halves / 2) + if halves % 2 == 1 { "½" } else { "" }
    }

    /// The day it was watched or rated.
    fn day(&self) -> &str { self.watched_on.as_deref().or(self.rated_on.as_deref()).unwrap_or_default() }
}

/// One line of the diary.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LetterboxdEntry {
    pub name: String,
    pub year: Option<i64>,
    pub rating: Option<f64>,
    /// When it was written down.
    pub day: String,
    pub watched_on: Option<String>,
    pub is_liked: bool,
    pub is_review: bool,
}

/// Everything the viewer has watched, from Letterboxd's own list of it and from the newest lines of the diary.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LetterboxdDiary {
    films: Vec<LetterboxdFilm>,
    /// When the whole list was brought in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brought_in: Option<Date>,
}

impl LetterboxdDiary {
    pub fn new(films: Vec<LetterboxdFilm>, brought_in: Option<Date>) -> LetterboxdDiary { LetterboxdDiary { films, brought_in } }

    pub fn films(&self) -> &[LetterboxdFilm] { &self.films }

    /// - `entries`: the newest first, as the feed has them.
    pub fn take(&mut self, entries: &[LetterboxdEntry]) {
        let mut places: FxHashMap<String, usize> = FxHashMap::with_capacity_and_hasher(self.films.len(), Default::default());
        for (place, film) in self.films.iter().enumerate() { places.entry(film.id()).or_insert(place); }
        for entry in entries.iter().rev() {
            let films = &mut self.films;
            let place = *places.entry(LetterboxdFilm::id_of(&entry.name, entry.year)).or_insert_with(|| {
                films.push(LetterboxdFilm::new(&entry.name, entry.year));
                films.len() - 1
            });
            let film = &mut films[place];
            if let Some(rating) = entry.rating {
                let last = film.rated_on.as_deref().unwrap_or_default();
                if film.rating.is_none() || entry.day.as_str() > last || entry.day == last && film.is_rating_sure != Some(true) {
                    (film.rating, film.rated_on, film.is_rating_sure) = (Some(rating), Some(entry.day.clone()), None);
                }
            }
            if let Some(watched) = &entry.watched_on && watched.as_str() > film.watched_on.as_deref().unwrap_or_default() { film.watched_on = Some(watched.clone()) }
            film.is_liked |= entry.is_liked;
            film.is_reviewed |= entry.is_review;
        }
    }

    /// The viewer's rating as the film's page has it.
    pub fn rate(&mut self, name: &str, year: Option<i64>, rating: f64, day: &str) {
        let plain = FilmName::plain(name);
        let same: Vec<usize> = (0..self.films.len()).filter(|place| FilmName::plain(&self.films[*place].name) == plain).collect();
        let place = LetterboxdFilm::best(&same, year, |place| self.films[place].year).unwrap_or(self.films.len());
        if place == self.films.len() { self.films.push(LetterboxdFilm::new(name, year)) }
        let film = &mut self.films[place];
        if film.rating == Some(rating) { return }
        (film.rating, film.rated_on, film.is_rating_sure) = (Some(rating), Some(day.to_owned()), Some(true));
    }

    /// The newest first, by the day it was watched or rated.
    pub fn newest_first(&self) -> Vec<&LetterboxdFilm> {
        let mut films: Vec<&LetterboxdFilm> = self.films.iter().collect();
        films.sort_by(|one, other| other.day().cmp(one.day()).then_with(|| (&one.name, one.year.unwrap_or(0)).cmp(&(&other.name, other.year.unwrap_or(0)))));
        films
    }

    /// Those the viewer rated highly or liked.
    pub fn loved(&self) -> Vec<&LetterboxdFilm> {
        let mut loved = self.newest_first();
        loved.retain(|film| film.rating.unwrap_or(0.0) >= 4.0 || film.is_liked && film.rating.unwrap_or(5.0) >= 3.0);
        loved
    }
}

/// The years of the films by their plain name, each once. 0 stands for a film whose year isn't known.
pub type LetterboxdYears = FxHashMap<String, Vec<i64>>;

/// The diary, ready to be asked about a film.
#[derive(Clone, Debug, Default)]
pub struct LetterboxdFilms {
    pub diary: LetterboxdDiary,
    pub years: Arc<LetterboxdYears>,
    /// Where they are in the diary, by their plain name.
    named: FxHashMap<String, Vec<usize>>,
}

impl PartialEq for LetterboxdFilms { fn eq(&self, other: &Self) -> bool { self.diary == other.diary } }

impl LetterboxdFilms {
    pub fn new(diary: LetterboxdDiary) -> LetterboxdFilms {
        let (mut years, mut named) = (LetterboxdYears::default(), FxHashMap::<String, Vec<usize>>::default());
        for (place, film) in diary.films.iter().enumerate() {
            let (name, year) = (FilmName::plain(&film.name), film.year.unwrap_or(0));
            let known = years.entry(name.clone()).or_default();
            if !known.contains(&year) { known.push(year) }
            named.entry(name).or_default().push(place);
        }
        LetterboxdFilms { diary, years: Arc::new(years), named }
    }

    /// `None` without a file that can be read.
    pub fn read(file: &Path) -> Option<LetterboxdFilms> { Some(LetterboxdFilms::new(serde_json::from_slice(&std::fs::read(file).ok()?).ok()?)) }

    /// - `release`: as add-ons write it, with the year at its start.
    pub fn film(&self, name: &str, release: Option<&str>) -> Option<&LetterboxdFilm> {
        if self.named.is_empty() { return None }
        let same = self.named.get(&FilmName::plain(name))?;
        LetterboxdFilm::best(same, FilmYears::year(release), |place| self.diary.films[place].year).map(|place| &self.diary.films[place])
    }
}
