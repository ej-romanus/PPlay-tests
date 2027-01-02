//! The viewer's profile on Letterboxd and the films they have watched and rated there.

mod film_name;
#[allow(clippy::module_inception)]
mod letterboxd;
mod letterboxd_diary;
mod letterboxd_export;
mod letterboxd_feed;
mod letterboxd_finder;
mod letterboxd_line;
mod letterboxd_page;
mod letterboxd_visit;
mod seen_titles;

pub use film_name::{FilmName, FilmYears};
pub use letterboxd::{Letterboxd, LetterboxdProfile, ReadsPicture};
pub use letterboxd_diary::{LetterboxdDiary, LetterboxdEntry, LetterboxdFilm, LetterboxdFilms, LetterboxdYears};
pub use letterboxd_export::{LetterboxdExport, Table};
pub use letterboxd_feed::LetterboxdFeed;
pub use letterboxd_finder::LetterboxdFinder;
pub use letterboxd_line::{AboutFilm, LetterboxdFilmsPage, LetterboxdWords};
pub use letterboxd_page::LetterboxdPage;
pub use letterboxd_visit::{Cookie, LetterboxdVisit, LetterboxdWeb, Purpose, VisitFilm, VisitFound, VisitStep, WebPolicy};
pub use seen_titles::SeenTitles;

#[cfg(test)]
mod tests;
