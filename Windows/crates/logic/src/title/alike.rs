//! What is known about films and series for comparing them. Putting them in order comes with the viewer's taste.

use crate::core::{Details, Poster, PosterShape, Url, address};
use crate::letterboxd::FilmYears;
use crate::shell::TitleRef;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What is known about a film or series for comparing it with others.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct AlikeTitle {
    pub id: String,
    pub r#type: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    /// The day it came out, as "2025-03-08".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
    pub genres: Vec<String>,
    /// Who directed and wrote it.
    pub makers: Vec<String>,
    pub cast: Vec<String>,
    /// Where it was made, or mostly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// IMDb's, up to 10.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i64>,
    /// Such as "Won 6 Oscars. 177 wins & 299 nominations total".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub awards: Option<String>,
    /// How many people watch it these days, as Trakt counts them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend: Option<i64>,
    /// Wide artwork, and its own lettering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<Url>,
}

/// The start of a description says what a film is about, and thousands of them are kept.
fn about(text: &str) -> String { text.chars().take(200).collect() }

impl AlikeTitle {
    pub fn of(title: &TitleRef, details: &Details) -> AlikeTitle {
        AlikeTitle {
            id: title.id.clone(),
            r#type: title.r#type.clone(),
            name: details.name.clone(),
            release: details.release.clone(),
            genres: AlikeGenres::usual(&details.genres),
            makers: details.directors.clone(),
            cast: details.cast.clone(),
            about: details.description.as_deref().map(about),
            ..AlikeTitle::default()
        }
    }

    pub fn of_poster(poster: &Poster) -> AlikeTitle {
        AlikeTitle {
            id: poster.id.clone(), r#type: poster.r#type.clone(), name: poster.name.clone(), poster: poster.poster.clone(), release: poster.release.clone(),
            day: poster.day.clone(), genres: AlikeGenres::usual(&poster.genres), ..AlikeTitle::default()
        }
    }

    /// The titles in an add-on's list, or the only one in its answer about a title. `None` for what is neither.
    pub fn read(answer: &[u8]) -> Option<Vec<AlikeTitle>> {
        let json: Value = serde_json::from_slice(answer).ok()?;
        if let Some(list) = json.get("metas").and_then(Value::as_array) { return Some(list.iter().filter_map(AlikeTitle::of_entry).collect()) }
        json.get("meta").filter(|meta| meta.is_object()).map(|meta| AlikeTitle::of_entry(meta).into_iter().collect())
    }

    fn of_entry(entry: &Value) -> Option<AlikeTitle> {
        let text = |key: &str| entry.get(key).and_then(Value::as_str);
        let link = |key: &str| text(key).and_then(address);
        let names = |key: &str| -> Vec<String> {
            entry.get(key).and_then(Value::as_array).map(|all| all.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default()
        };
        let (id, r#type, name) = (text("id")?.to_owned(), text("type")?.to_owned(), text("name")?.to_owned());
        Some(AlikeTitle {
            id,
            r#type,
            name,
            poster: link("poster"),
            release: text("releaseInfo").map(str::to_owned),
            day: text("released").map(|day| day.chars().take(10).collect()),
            genres: AlikeGenres::usual(&names("genres")),
            makers: AlikeGenres::joined(names("director"), &names("writer")),
            cast: names("cast"),
            country: text("country").and_then(|all| all.split(',').find(|one| !one.is_empty())).map(|one| one.trim().to_owned()),
            about: text("description").map(about),
            rating: text("imdbRating").and_then(|rating| rating.parse().ok()),
            minutes: text("runtime").and_then(minutes),
            awards: text("awards").map(str::to_owned),
            trend: entry
                .get("popularities")
                .and_then(|all| all.get("trakt"))
                .and_then(|count| count.as_i64().or_else(|| count.as_f64().map(|count| count as i64))),
            background: link("background"),
            logo: link("logo"),
        })
    }

    pub fn as_poster(&self) -> Poster {
        Poster {
            id: self.id.clone(),
            r#type: self.r#type.clone(),
            name: self.name.clone(),
            poster: self.poster.clone(),
            shape: PosterShape::Poster,
            release: self.release.clone(),
            day: self.day.clone(),
            genres: self.genres.clone(),
            background: self.background.clone(),
            logo: self.logo.clone(),
            has_oscar: self.has_won("Oscar").then_some(true),
        }
    }

    pub fn year(&self) -> Option<i64> { FilmYears::year(self.release.as_deref()) }

    /// "Won 6 Oscars. 177 wins", but not "Nominated for 1 Oscar".
    pub fn has_won(&self, prize: &str) -> bool {
        self.awards
            .as_deref()
            .filter(|awards| awards.starts_with("Won "))
            .and_then(|awards| awards.split('.').next())
            .is_some_and(|sentence| sentence.contains(prize))
    }

    /// Each title once, with the genres of all lists it is in.
    pub fn once(titles: Vec<AlikeTitle>) -> Vec<AlikeTitle> {
        let (mut places, mut once) = (FxHashMap::default(), Vec::<AlikeTitle>::with_capacity(titles.len()));
        for title in titles {
            if let Some(&place) = places.get(&title.id) {
                let known: &mut AlikeTitle = &mut once[place];
                known.genres = AlikeGenres::joined(std::mem::take(&mut known.genres), &title.genres);
            } else {
                places.insert(title.id.clone(), once.len());
                once.push(title);
            }
        }
        once
    }
}

/// "142 min", and whatever comes after that.
fn minutes(text: &str) -> Option<i64> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &text[digits..];
    if !(1..=4).contains(&digits) || !rest.strip_prefix(' ').unwrap_or(rest).starts_with("min") { return None }
    text[..digits].parse().ok()
}

/// Add-ons write genres in ways of their own.
pub struct AlikeGenres;

impl AlikeGenres {
    /// Those with a list of popular films, and one of series.
    pub const LISTED: [&'static str; 19] = ["Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy",
                                            "History", "Horror", "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western"];

    /// Only series have these.
    pub const LISTED_FOR_SERIES: [&'static str; 3] = ["Reality-TV", "Talk-Show", "Game-Show"];

    /// "Science Fiction & Fantasy" becomes "Sci-Fi" and "Fantasy". What nobody knows stays as it is.
    pub fn usual(genres: &[impl AsRef<str>]) -> Vec<String> {
        let mut usual: Vec<String> = Vec::with_capacity(genres.len());
        for part in genres.iter().flat_map(|genre| genre.as_ref().split(['&', '/', ','])) {
            let name = part.trim();
            let genre = AlikeGenres::LISTED
                .iter()
                .find(|known| known.eq_ignore_ascii_case(name))
                .copied()
                .or_else(|| AlikeGenres::other(&name.to_lowercase()))
                .unwrap_or(name);
            if !genre.is_empty() && !usual.iter().any(|known| known == genre) {
                usual.push(genre.to_owned())
            }
        }
        usual
    }

    fn other(small: &str) -> Option<&'static str> {
        Some(match small {
            "science fiction" | "science-fiction" | "scifi" | "sci fi" => "Sci-Fi",
            "sports" => "Sport",
            "historical" => "History",
            "biopic" => "Biography",
            "animated" | "anime" => "Animation",
            "romantic" => "Romance",
            "kids" | "children" => "Family",
            "suspense" => "Thriller",
            "musical" => "Music",
            _ => return None,
        })
    }

    pub fn joined(mut genres: Vec<String>, more: &[String]) -> Vec<String> {
        let had = genres.len();
        for one in more { if !genres[..had].contains(one) { genres.push(one.clone()) } }
        genres
    }
}
