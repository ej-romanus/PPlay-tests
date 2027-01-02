//! What the viewer has seen or begun.

use super::{FilmName, FilmYears, Letterboxd, LetterboxdYears};
use crate::core::{Core, Poster};
use crate::home::Unwanted;
use crate::title::AlikeTitle;
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// What the viewer has seen or begun: by its id where Stremio's library knows it, and by name and year for films from Letterboxd. A copy costs nothing, and can
/// go to another thread.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeenTitles {
    pub ids: Arc<FxHashSet<String>>,
    /// What they aren't interested in.
    pub unwanted: Arc<FxHashSet<String>>,
    pub films: Arc<LetterboxdYears>,
}

impl SeenTitles {
    pub fn new(ids: impl IntoIterator<Item = String>, films: LetterboxdYears) -> SeenTitles {
        SeenTitles { ids: Arc::new(ids.into_iter().collect()), unwanted: Arc::default(), films: Arc::new(films) }
    }

    /// - `release`: as add-ons write it, with the year at its start.
    pub fn contains(&self, id: &str, r#type: &str, name: &str, release: Option<&str>) -> bool { self.holds(id, r#type, name, || FilmYears::year(release)) }

    pub fn contains_title(&self, id: &str, r#type: &str, name: &str, year: Option<i64>) -> bool { self.holds(id, r#type, name, || year) }

    fn holds(&self, id: &str, r#type: &str, name: &str, year: impl FnOnce() -> Option<i64>) -> bool {
        if self.ids.contains(id) || self.unwanted.contains(id) { return true }
        if r#type != "movie" || self.films.is_empty() { return false }
        let Some(years) = self.films.get(&FilmName::plain(name)) else { return false };
        let year = year();
        years.iter().any(|one| FilmYears::fit(Some(*one).filter(|one| *one != 0), year))
    }

    pub fn contains_poster(&self, poster: &Poster) -> bool { self.contains(&poster.id, &poster.r#type, &poster.name, poster.release.as_deref()) }
    pub fn contains_alike(&self, title: &AlikeTitle) -> bool { self.contains(&title.id, &title.r#type, &title.name, title.release.as_deref()) }
}

impl Core {
    /// What nothing should suggest: with it goes what the viewer isn't interested in.
    pub fn seen_titles(&self) -> SeenTitles { SeenTitles { ids: self.seen.get(), unwanted: Unwanted::shared().ids(), films: Letterboxd::shared().films().years.clone() } }
}
