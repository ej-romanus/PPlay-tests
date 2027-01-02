//! Finds the ids of films that Letterboxd only names.

use super::{FilmName, FilmYears, LetterboxdFilm};
use crate::anime::{Fetch, KeptAnswers};
use crate::core::Url;
use crate::title::AlikeTitle;
use pplay_base::{Date, exec};
use std::path::Path;
use std::rc::Rc;

/// Finds the ids of films that Letterboxd only names, in the same public list that searching uses. What it finds stays on this device.
#[derive(Clone)]
pub struct LetterboxdFinder { answers: KeptAnswers<Vec<AlikeTitle>> }

impl LetterboxdFinder {
    const DAY: f64 = 24.0 * 60.0 * 60.0;
    /// More than a page has rows for.
    pub const MOST: usize = 20;

    pub fn new(folder: &Path, fetch: Fetch) -> LetterboxdFinder {
        LetterboxdFinder {
            answers: KeptAnswers::new(folder.join("Found.json"), 100, fetch, Rc::new(Date::now), |answer| {
                // The film is among the first or not at all.
                AlikeTitle::read(answer).map(|titles| titles.into_iter().filter(|title| title.r#type == "movie").take(10).collect())
            }, None, |titles| if titles.is_empty() { LetterboxdFinder::DAY } else { 60.0 * LetterboxdFinder::DAY }),
        }
    }

    /// In the same order, without those that the list doesn't have.
    pub async fn titles(&self, films: &[LetterboxdFilm]) -> Vec<AlikeTitle> {
        let found = exec::all(films.iter().take(LetterboxdFinder::MOST).map(|film| async move {
            let titles = self.answers.value(&film.id(), LetterboxdFinder::address(&film.name)?).await?;
            LetterboxdFinder::pick(film, &titles).cloned()
        })).await;
        found.into_iter().flatten().collect()
    }

    pub fn pick<'a>(film: &LetterboxdFilm, titles: &'a [AlikeTitle]) -> Option<&'a AlikeTitle> {
        let name = FilmName::plain(&film.name);
        let same: Vec<&AlikeTitle> = titles.iter().filter(|title| FilmName::plain(&title.name) == name).collect();
        LetterboxdFilm::best(&same, film.year, |title| FilmYears::year(title.release.as_deref()))
    }

    pub fn address(name: &str) -> Option<Url> {
        // A slash or an "&" in a name would end it.
        let mut text = String::from("https://v3-cinemeta.strem.io/catalog/movie/top/search=");
        for byte in name.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { text.push(byte as char) } else { text.push_str(&format!("%{byte:02X}")) }
        }
        Url::parse(&(text + ".json")).ok()
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.answers.flush().await }
}
