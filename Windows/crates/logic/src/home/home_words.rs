//! How Home puts what add-ons and the core know into words.

use crate::core::{About, TypeName};
use crate::title::AlikeGenres;
use pplay_base::{tr, tr_known};

pub struct HomeWords;

/// What says nothing by itself, beside the genres and numbers.
const BARE: [&str; 14] = ["popular", "new", "newest", "top", "best", "rated", "trending", "featured", "latest", "recent", "upcoming",
                          "recommended", "acclaimed", "classic"];

fn is_bare(word: &str) -> bool { BARE.contains(&word) || word == "animated" || word.parse::<i64>().is_ok() || is_genre(word) }

fn is_genre(word: &str) -> bool {
    AlikeGenres::LISTED.iter().chain(&AlikeGenres::LISTED_FOR_SERIES).any(|genre| genre.split('-').any(|part| part.eq_ignore_ascii_case(word)))
}

impl HomeWords {
    // Rows

    /// "Popular" is the name of many rows, so it becomes "Popular films" or "Popular series". "Something lighter" stays as it is.
    /// - `is_shared`: a row of another kind has the same name, as with "Netflix" for films and for series.
    pub fn row(name: &str, r#type: &str, is_shared: bool) -> String {
        let name = name.trim();
        if name.is_empty() { return TypeName::of(r#type) }
        if let Some(listed) = HomeWords::listed(name) { return listed }
        let (small, type_small) = (name.to_lowercase(), r#type.to_lowercase());
        let parts: Vec<&str> = small.split(|letter: char| !letter.is_alphanumeric()).filter(|part| !part.is_empty()).collect();
        let (kind, says_it) = match r#type {
            "movie" => ("films", parts.iter().any(|part| ["film", "films", "movie", "movies", "cinema"].contains(part))),
            "series" => ("series", parts.iter().any(|part| ["series", "show", "shows", "tv"].contains(part))),
            _ => (r#type, parts.iter().any(|part| *part == type_small || part.strip_suffix('s') == Some(&type_small))),
        };
        if kind.is_empty() || says_it || !is_shared && !parts.iter().all(|part| is_bare(part)) { return name.to_owned() }
        // "Popular films" has its own word order in many languages.
        let (whole, known) = (format!("{name} {kind}"), tr_known(name));
        let said = tr_known(&whole);
        if said != whole { return said }
        match r#type { "movie" => tr!("%@ films", known), "series" => tr!("%@ series", known), _ => format!("{known}, {kind}") }
    }

    /// What add-ons often call a list, in the viewer's language: "Popular movies" is there as "Popular films". `None` in English, and
    /// for names that only one add-on has.
    pub fn listed(name: &str) -> Option<String> {
        let mut plain = name.to_lowercase();
        if !plain.contains(' ') { return None }
        for (theirs, ours) in [(" movies", " films"), (" tv shows", " series"), (" shows", " series")] {
            if plain.ends_with(theirs) { plain.replace_range(plain.len() - theirs.len().., ours) }
        }
        let mut letters = plain.chars();
        let asked: String = letters.next()?.to_uppercase().chain(letters).collect();
        Some(tr_known(&asked)).filter(|said| said.to_lowercase() != plain)
    }

    // Lengths

    /// "1 h 58 min" from "118 min". What makes no sense stays as the add-on wrote it.
    pub fn runtime(text: &str) -> Option<String> {
        let text = text.trim();
        if let Some(minutes) = HomeWords::minutes(text) { return Some(HomeWords::length(minutes)) }
        (!text.is_empty()).then(|| text.to_owned())
    }

    pub fn length(minutes: i64) -> String {
        let (hours, rest) = (minutes / 60, minutes % 60);
        if hours == 0 { tr!("%@ min", rest) } else if rest == 0 { tr!("%@ h", hours) } else { tr!("%@ h %@ min", hours, rest) }
    }

    /// For the screen reader, which reads "min" in its own way.
    pub fn spoken_length(minutes: i64) -> String {
        let (hours, rest) = (minutes / 60, minutes % 60);
        let (hours, rest) = ((hours != 0).then(|| tr!("%lld hours", count = hours)), (rest != 0).then(|| tr!("%lld minutes", count = rest)));
        [hours, rest].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    /// From "118 min", "118", "1h 58min" and "1 hr 58 m".
    pub fn minutes(text: &str) -> Option<i64> {
        let (mut total, mut number, mut has_unit) = (0, None::<i64>, false);
        for letter in text.chars().flat_map(char::to_lowercase) {
            if let Some(digit) = letter.to_digit(10) {
                let so_far = number.unwrap_or(0);
                if so_far >= 10_000 { return None }
                number = Some(so_far * 10 + i64::from(digit));
            } else if let Some(found) = number.filter(|_| letter == 'h' || letter == 'm') {
                total += if letter == 'h' { found * 60 } else { found };
                (number, has_unit) = (None, true);
            } else if letter != ' ' && !(letter.is_alphabetic() && number.is_none() && has_unit) {
                return None;
            }
        }
        total += number.unwrap_or(0);
        (total > 0).then_some(total)
    }

    // About a title

    pub fn facts(about: &About) -> Vec<String> {
        let seasons = about.seasons.filter(|seasons| *seasons > 0).map(|seasons| tr!("%lld seasons", count = seasons));
        [about.genres.first().map(|genre| tr_known(genre)), seasons.or_else(|| about.runtime.as_deref().and_then(HomeWords::runtime)),
         about.release.as_deref().and_then(HomeWords::year).map(str::to_owned)].into_iter().flatten().filter(|fact| !fact.is_empty()).collect()
    }

    /// The first year of "2019-2023".
    pub fn year(release: &str) -> Option<&str> { release.trim().get(..4).filter(|year| year.bytes().all(|digit| digit.is_ascii_digit())) }

    /// On one line, however the add-on wrote it. `None` when there is nothing in it.
    pub fn story(text: &str) -> Option<String> {
        let mut words = text.split_whitespace();
        let mut story = String::with_capacity(text.len());
        story.push_str(words.next()?);
        for word in words { story.push(' '); story.push_str(word) }
        Some(story)
    }
}
